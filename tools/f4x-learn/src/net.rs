//! The battle agent's network (`docs/learning-ai.md` 7.2, 7.3), in Burn.

use burn::module::Param;
use burn::nn::{Linear, LinearConfig};
use burn::prelude::*;
use burn::tensor::activation::{log_softmax, relu};

use crate::act::{AIM_VOCAB, CELLS, MANA_VOCAB, UNIT_VOCAB, WIZARD_VOCAB};
use crate::obs::{
    Observation, FLEE_VALUE, GLOBALS, GRID_CHANNELS, MAX_SPELLS, MAX_UNITS, SPELL_FEATURES,
};

const H: usize = 128;
const HS: usize = 64;
const CTX: usize = 256;
const NEG: f32 = 1.0e9;

#[derive(Module, Debug)]
pub struct PolicyNet {
    grid_lin: Linear,
    unit_lin: Linear,
    spell_lin: Linear,
    glob_lin: Linear,
    ctx_lin: Linear,
    head_lin: Linear,
    move_lin: Linear,
    wall_a_lin: Linear,
    wall_s_lin: Linear,
    done_lin: Linear,
    att1: Linear,
    att2: Linear,
    sho1: Linear,
    sho2: Linear,
    val1: Linear,
    val2: Linear,
    wiz_lin: Linear,
    aim_hid: Linear,
    aim_cell: Linear,
    aim_none: Linear,
    ptr1: Linear,
    ptr2: Linear,
    mana_lin: Linear,
    adv_gain: Param<Tensor<1>>,
    flee_gain: Param<Tensor<1>>,
}

pub struct Inputs {
    pub n: usize,
    grid: Tensor<2>,
    units: Tensor<3>,
    unit_mask: Tensor<2>,
    spells: Tensor<3>,
    spell_mask: Tensor<2>,
    globals: Tensor<2>,
}

pub struct Trunk {
    ctx: Tensor<2>,
    tokens: Tensor<3>,
    spell_tokens: Tensor<3>,
    flee_value: Tensor<2>,
}

fn f32s(v: Vec<f32>, shape: impl Into<burn::tensor::Shape>, device: &Device) -> TensorData {
    let _ = device;
    TensorData::new(v, shape)
}

impl Inputs {
    pub fn new(obs: &[&Observation], unit_features: usize, device: &Device) -> Self {
        let n = obs.len();
        let cat = |f: &dyn Fn(&Observation) -> Vec<f32>| -> Vec<f32> {
            obs.iter().flat_map(|o| f(o)).collect()
        };
        let mask = |m: &[bool]| -> Vec<f32> { m.iter().map(|&b| f32::from(b)).collect() };
        Self {
            n,
            grid: Tensor::from_data(
                f32s(cat(&|o| o.grid.clone()), [n, GRID_CHANNELS * CELLS], device),
                device,
            ),
            units: Tensor::from_data(
                f32s(
                    cat(&|o| o.units.clone()),
                    [n, MAX_UNITS, unit_features],
                    device,
                ),
                device,
            ),
            unit_mask: Tensor::from_data(
                f32s(cat(&|o| mask(&o.unit_mask)), [n, MAX_UNITS], device),
                device,
            ),
            spells: Tensor::from_data(
                f32s(
                    cat(&|o| o.spells.clone()),
                    [n, MAX_SPELLS, SPELL_FEATURES],
                    device,
                ),
                device,
            ),
            spell_mask: Tensor::from_data(
                f32s(cat(&|o| mask(&o.spell_mask)), [n, MAX_SPELLS], device),
                device,
            ),
            globals: Tensor::from_data(
                f32s(cat(&|o| o.globals.clone()), [n, GLOBALS], device),
                device,
            ),
        }
    }
}

pub fn masked(logits: Tensor<2>, mask: Tensor<2>) -> Tensor<2> {
    logits + mask.sub_scalar(1.0).mul_scalar(NEG)
}

impl PolicyNet {
    pub fn placeholder() -> Self {
        Self::new(1, &Device::flex())
    }

    pub fn new(unit_features: usize, device: &Device) -> Self {
        let lin = |i: usize, o: usize| LinearConfig::new(i, o).init(device);
        Self {
            grid_lin: lin(GRID_CHANNELS * CELLS, H),
            unit_lin: lin(unit_features, H),
            spell_lin: lin(SPELL_FEATURES, HS),
            glob_lin: lin(GLOBALS, 32),
            ctx_lin: lin(H + H + HS + 32, CTX),
            head_lin: lin(CTX + H, 256),
            move_lin: lin(256, CELLS),
            wall_a_lin: lin(256, CELLS),
            wall_s_lin: lin(256, CELLS),
            done_lin: lin(256, 1),
            att1: lin(H + H, 64),
            att2: lin(64, 1),
            sho1: lin(H + H, 64),
            sho2: lin(64, 1),
            val1: lin(CTX, 128),
            val2: lin(128, 1),
            wiz_lin: lin(CTX, WIZARD_VOCAB),
            aim_hid: lin(CTX + HS, 256),
            aim_cell: lin(256, CELLS),
            aim_none: lin(256, 1),
            ptr1: lin(HS + H, 64),
            ptr2: lin(64, 1),
            mana_lin: lin(CTX + HS, MANA_VOCAB),
            adv_gain: Param::from_tensor(Tensor::from_floats([2.0f32], device)),
            flee_gain: Param::from_tensor(Tensor::from_floats([12.0f32], device)),
        }
    }

    pub fn trunk(&self, x: &Inputs) -> Trunk {
        let g = relu(self.grid_lin.forward(x.grid.clone()));
        let tokens = relu(self.unit_lin.forward(x.units.clone()));
        let m3 = x.unit_mask.clone().unsqueeze_dim::<3>(2);
        let count = x.unit_mask.clone().sum_dim(1).clamp_min(1.0);
        let pooled = (tokens.clone() * m3).sum_dim(1).squeeze_dim::<2>(1) / count;
        let spell_tokens = relu(self.spell_lin.forward(x.spells.clone()));
        let s3 = x.spell_mask.clone().unsqueeze_dim::<3>(2);
        let s_count = x.spell_mask.clone().sum_dim(1).clamp_min(1.0);
        let s_pooled = (spell_tokens.clone() * s3).sum_dim(1).squeeze_dim::<2>(1) / s_count;
        let gl = relu(self.glob_lin.forward(x.globals.clone()));
        let ctx = relu(
            self.ctx_lin
                .forward(Tensor::cat(vec![g, pooled, s_pooled, gl], 1)),
        );
        let n = x.n;
        let flee_value = x.globals.clone().slice([0..n, FLEE_VALUE..FLEE_VALUE + 1]);
        Trunk {
            ctx,
            tokens,
            spell_tokens,
            flee_value,
        }
    }

    pub fn value(&self, t: &Trunk) -> Tensor<1> {
        let v = self.val2.forward(relu(self.val1.forward(t.ctx.clone())));
        v.squeeze_dim::<1>(1)
    }

    fn pointer(from: Tensor<2>, tokens: Tensor<3>, l1: &Linear, l2: &Linear) -> Tensor<2> {
        let rows = from.clone().unsqueeze_dim::<3>(1).repeat_dim(1, MAX_UNITS);
        let joined = Tensor::cat(vec![rows, tokens], 2);
        l2.forward(relu(l1.forward(joined))).squeeze_dim::<2>(2)
    }

    fn pick(tokens: Tensor<3>, one_hot: Tensor<2>) -> Tensor<2> {
        (tokens * one_hot.unsqueeze_dim::<3>(2))
            .sum_dim(1)
            .squeeze_dim::<2>(1)
    }

    pub fn unit_logits(&self, t: &Trunk, actor: Tensor<2>, advice: Tensor<2>) -> Tensor<2> {
        let h_a = Self::pick(t.tokens.clone(), actor);
        let z = relu(
            self.head_lin
                .forward(Tensor::cat(vec![t.ctx.clone(), h_a.clone()], 1)),
        );
        let attack = Self::pointer(h_a.clone(), t.tokens.clone(), &self.att1, &self.att2);
        let shoot = Self::pointer(h_a, t.tokens.clone(), &self.sho1, &self.sho2);
        let logits = Tensor::cat(
            vec![
                self.move_lin.forward(z.clone()),
                attack,
                shoot,
                self.wall_a_lin.forward(z.clone()),
                self.wall_s_lin.forward(z.clone()),
                self.done_lin.forward(z),
            ],
            1,
        );
        debug_assert_eq!(logits.dims()[1], UNIT_VOCAB);
        let gain = self.adv_gain.val().unsqueeze_dim::<2>(0);
        logits + advice * gain
    }

    pub fn wizard_logits(&self, t: &Trunk) -> Tensor<2> {
        let logits = self.wiz_lin.forward(t.ctx.clone());
        let edge = t.flee_value.clone() - self.value(t).detach().unsqueeze_dim::<2>(1);
        let gain = self.flee_gain.val().unsqueeze_dim::<2>(0);
        let mut at_flee = vec![0.0f32; WIZARD_VOCAB];
        at_flee[crate::act::FLEE] = 1.0;
        let at_flee = Tensor::<2>::from_data(
            TensorData::new(at_flee, [1, WIZARD_VOCAB]),
            &logits.device(),
        );
        logits + edge * gain * at_flee
    }

    pub fn aim_logits(&self, t: &Trunk, spell: Tensor<2>) -> Tensor<2> {
        let e = (t.spell_tokens.clone() * spell.unsqueeze_dim::<3>(2))
            .sum_dim(1)
            .squeeze_dim::<2>(1);
        let z = relu(
            self.aim_hid
                .forward(Tensor::cat(vec![t.ctx.clone(), e.clone()], 1)),
        );
        let ptr = Self::pointer(e, t.tokens.clone(), &self.ptr1, &self.ptr2);
        let logits = Tensor::cat(
            vec![
                self.aim_none.forward(z.clone()),
                ptr,
                self.aim_cell.forward(z),
            ],
            1,
        );
        debug_assert_eq!(logits.dims()[1], AIM_VOCAB);
        logits
    }

    pub fn mana_logits(&self, t: &Trunk, spell: Tensor<2>) -> Tensor<2> {
        let e = (t.spell_tokens.clone() * spell.unsqueeze_dim::<3>(2))
            .sum_dim(1)
            .squeeze_dim::<2>(1);
        self.mana_lin
            .forward(Tensor::cat(vec![t.ctx.clone(), e], 1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Nudge {
    pub spell: f32,
    pub flee: f32,
    pub attack: f32,
    pub shoot: f32,
    pub walk: f32,
    pub done: f32,
    pub wall: f32,
    pub more_mana: f32,
}

impl Nudge {
    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

fn bump(lin: &mut Linear, delta: &[f32]) {
    if let Some(b) = lin.bias.take() {
        let device = b.val().device();
        let n = b.val().dims()[0];
        let v: Vec<f32> = (0..n)
            .map(|i| if delta.len() == 1 { delta[0] } else { delta[i] })
            .collect();
        let d = Tensor::<1>::from_data(TensorData::new(v, [n]), &device);
        lin.bias = Some(b.map(|t| t + d));
    }
}

fn jitter<const D: usize>(t: Tensor<D>, sigma: f32, rng: &mut impl rand::Rng) -> Tensor<D> {
    let device = t.device();
    let dims = t.dims();
    let mut v = t.into_data().try_to_vec::<f32>().unwrap_or_default();
    let n = v.len().max(1) as f32;
    let mean = v.iter().sum::<f32>() / n;
    let sd = (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n).sqrt();
    for x in &mut v {
        let (a, b): (f32, f32) = (rng.gen_range(1.0e-7..1.0), rng.gen());
        let z = (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos();
        *x += sigma * sd * z;
    }
    Tensor::<D>::from_data(TensorData::new(v, dims), &device)
}

impl PolicyNet {
    fn layers_mut(&mut self) -> Vec<&mut Linear> {
        vec![
            &mut self.grid_lin,
            &mut self.unit_lin,
            &mut self.spell_lin,
            &mut self.glob_lin,
            &mut self.ctx_lin,
            &mut self.head_lin,
            &mut self.move_lin,
            &mut self.wall_a_lin,
            &mut self.wall_s_lin,
            &mut self.done_lin,
            &mut self.att1,
            &mut self.att2,
            &mut self.sho1,
            &mut self.sho2,
            &mut self.val1,
            &mut self.val2,
            &mut self.wiz_lin,
            &mut self.aim_hid,
            &mut self.aim_cell,
            &mut self.aim_none,
            &mut self.ptr1,
            &mut self.ptr2,
            &mut self.mana_lin,
        ]
    }

    pub fn nudged(mut self, nudge: &Nudge) -> Self {
        if nudge.is_zero() {
            return self;
        }
        bump(&mut self.att2, &[nudge.attack]);
        bump(&mut self.sho2, &[nudge.shoot]);
        bump(&mut self.move_lin, &[nudge.walk]);
        bump(&mut self.done_lin, &[nudge.done]);
        bump(&mut self.wall_a_lin, &[nudge.wall]);
        bump(&mut self.wall_s_lin, &[nudge.wall]);
        let mut wiz = vec![0.0f32; WIZARD_VOCAB];
        wiz[crate::act::FLEE] = nudge.flee;
        for w in &mut wiz[crate::act::SPELL..] {
            *w = nudge.spell;
        }
        bump(&mut self.wiz_lin, &wiz);
        bump(&mut self.mana_lin, &[0.0, nudge.more_mana]);
        self
    }

    pub fn jittered(mut self, sigma: f32, rng: &mut impl rand::Rng) -> Self {
        if sigma <= 0.0 {
            return self;
        }
        for lin in self.layers_mut() {
            let w = lin.weight.clone().map(|t| jitter(t, sigma, rng));
            lin.weight = w;
            if let Some(b) = lin.bias.take() {
                lin.bias = Some(b.map(|t| jitter(t, sigma, rng)));
            }
        }
        self
    }
}

pub fn matrix(rows: Vec<Vec<f32>>, width: usize, device: &Device) -> Tensor<2> {
    let n = rows.len();
    let flat: Vec<f32> = rows.into_iter().flatten().collect();
    Tensor::from_data(TensorData::new(flat, [n, width]), device)
}

pub fn log_probs(logits: Tensor<2>, mask: Tensor<2>) -> Tensor<2> {
    log_softmax(masked(logits, mask), 1)
}

fn shape_file(checkpoint: &std::path::Path) -> std::path::PathBuf {
    // `NAME` and `NAME.bpk` name the same record, also when NAME has a dot.
    let name = checkpoint.to_string_lossy();
    let stem = name.strip_suffix(".bpk").unwrap_or(&name);
    std::path::PathBuf::from(format!("{stem}.shape.ron"))
}

pub fn save_checkpoint(
    net: PolicyNet,
    spec: &crate::obs::ObsSpec,
    path: &std::path::Path,
) -> Result<(), String> {
    use burn::module::Module;
    // Burn swaps what follows the last dot for `.bpk`: give it the full file name.
    let name = path.to_string_lossy();
    let file = if name.ends_with(".bpk") {
        path.to_path_buf()
    } else {
        std::path::PathBuf::from(format!("{name}.bpk"))
    };
    net.save_file(file).map_err(|e| format!("{e:?}"))?;
    let text = ron::ser::to_string_pretty(&spec.signature(), ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(shape_file(path), text).map_err(|e| e.to_string())
}

pub fn load_checkpoint(
    spec: &crate::obs::ObsSpec,
    path: &std::path::Path,
    device: &Device,
) -> Result<PolicyNet, String> {
    use burn::module::Module;
    let shape = shape_file(path);
    let text = std::fs::read_to_string(&shape).map_err(|_| {
        format!(
            "{} has no record of what it reads ({} is missing): it was saved before checkpoints \
             had one, and cannot be told apart from a mismatched one; train again",
            path.display(),
            shape.display()
        )
    })?;
    let saved: crate::obs::Signature =
        ron::from_str(&text).map_err(|e| format!("{}: {e}", shape.display()))?;
    let diff = saved.differences(&spec.signature());
    if !diff.is_empty() {
        return Err(format!(
            "{} was trained on other rules than these: {}; train again",
            path.display(),
            diff.join("; ")
        ));
    }
    Ok(PolicyNet::new(spec.unit_features(), device).load_file(path))
}

#[cfg(test)]
mod variant_tests {
    use super::*;
    use rand::SeedableRng;

    fn bias(lin: &Linear) -> Vec<f32> {
        lin.bias
            .as_ref()
            .unwrap()
            .val()
            .into_data()
            .try_to_vec::<f32>()
            .unwrap()
    }

    fn weights(lin: &Linear) -> Vec<f32> {
        lin.weight.val().into_data().try_to_vec::<f32>().unwrap()
    }

    fn all(net: &mut PolicyNet) -> Vec<Vec<f32>> {
        net.layers_mut()
            .into_iter()
            .flat_map(|l| [weights(l), bias(l)])
            .collect()
    }

    #[test]
    fn a_zero_nudge_and_zero_noise_change_nothing() {
        let device = Device::flex();
        let mut net = PolicyNet::new(7, &device);
        let before = all(&mut net);
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(1);
        let mut same = net.nudged(&Nudge::default()).jittered(0.0, &mut rng);
        assert_eq!(all(&mut same), before);
    }

    #[test]
    fn a_nudge_adds_to_the_named_biases_and_only_those() {
        let device = Device::flex();
        let mut net = PolicyNet::new(7, &device);
        let before = all(&mut net);
        let nudge = Nudge {
            spell: 1.0,
            flee: -2.0,
            attack: 0.5,
            done: 3.0,
            more_mana: 4.0,
            ..Nudge::default()
        };
        let mut moved = net.nudged(&nudge);
        let after = all(&mut moved);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
        let mut changed = 0;
        for (k, (a, b)) in after.iter().zip(&before).enumerate() {
            if a != b {
                changed += 1;
                assert_eq!(k % 2, 1, "a weight changed");
            }
        }
        assert_eq!(changed, 4, "wizard, mana, attack and done biases");
        let wiz = bias(&moved.wiz_lin);
        let base = &before[2 * 16 + 1];
        assert!(close(wiz[crate::act::SKIP], base[crate::act::SKIP]));
        assert!(close(wiz[crate::act::FLEE], base[crate::act::FLEE] - 2.0));
        for k in crate::act::SPELL..WIZARD_VOCAB {
            assert!(close(wiz[k], base[k] + 1.0));
        }
        let mana = bias(&moved.mana_lin);
        let base = &before[2 * 22 + 1];
        assert!(close(mana[0], base[0]) && close(mana[1], base[1] + 4.0));
        assert!(close(bias(&moved.att2)[0], before[2 * 11 + 1][0] + 0.5));
        assert!(close(bias(&moved.done_lin)[0], before[2 * 9 + 1][0] + 3.0));
    }

    #[test]
    fn noise_follows_its_seed_and_scales_with_sigma() {
        let device = Device::flex();
        let net = PolicyNet::new(7, &device);
        let run = |sigma: f32, seed: u64| {
            let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed);
            let mut n = net.clone().jittered(sigma, &mut rng);
            all(&mut n)
        };
        let mut base = net.clone();
        let base = all(&mut base);
        assert_eq!(run(0.05, 1), run(0.05, 1));
        assert_ne!(run(0.05, 1), run(0.05, 2));
        let spread = |v: Vec<Vec<f32>>| {
            v.iter()
                .flatten()
                .zip(base.iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .sum::<f32>()
        };
        assert!(spread(run(0.01, 1)) < spread(run(0.1, 1)));
        assert!(spread(run(0.01, 1)) > 0.0);
    }
}
