//! A rough GPU memory estimate for fine-tuning, so a plan can be checked against the
//! card before anything is trained. It is an estimate: always confirm with a smoke run.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Full,
    Lora,
    Qlora,
}

#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub params: f64,
    pub method: Method,
    pub batch: f64,
    pub seq_len: f64,
    pub hidden: f64,
    pub layers: f64,
    pub gradient_checkpointing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub weights_gb: f64,
    pub trainable_gb: f64,
    pub activations_gb: f64,
    pub overhead_gb: f64,
}

impl Estimate {
    pub fn total_gb(&self) -> f64 {
        self.weights_gb + self.trainable_gb + self.activations_gb + self.overhead_gb
    }

    /// Fits with 10% of the GPU left free.
    pub fn fits(&self, gpu_gb: f64) -> bool {
        self.total_gb() <= gpu_gb * 0.9
    }
}

const GB: f64 = 1e9;
/// LoRA adapters usually train well under 1% of the weights.
const LORA_FRACTION: f64 = 0.01;
/// fp32 master copy, gradient, and two Adam moments per trainable parameter.
const BYTES_PER_TRAINABLE: f64 = 16.0;

impl Plan {
    /// Hidden size and depth from the parameter count, for when they are not given.
    pub fn guess_shape(params: f64) -> (f64, f64) {
        let billions = params / 1e9;
        let layers = (24.0 * billions.powf(0.25)).round().max(4.0);
        let hidden = (params / (12.0 * layers)).sqrt();
        (hidden, layers)
    }

    pub fn estimate(&self) -> Estimate {
        let weight_bytes = match self.method {
            Method::Full | Method::Lora => 2.0,
            Method::Qlora => 0.55,
        };
        let trainable = match self.method {
            Method::Full => self.params,
            Method::Lora | Method::Qlora => self.params * LORA_FRACTION,
        };
        // bf16 activations kept per layer: about 34 * hidden values per token without
        // checkpointing, about 2 * hidden with it.
        let per_token = if self.gradient_checkpointing {
            2.0
        } else {
            34.0
        };
        let activations = self.batch * self.seq_len * self.hidden * self.layers * per_token * 2.0;
        Estimate {
            weights_gb: self.params * weight_bytes / GB,
            trainable_gb: trainable * BYTES_PER_TRAINABLE / GB,
            activations_gb: activations / GB,
            overhead_gb: 0.8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(params: f64, method: Method) -> Plan {
        let (hidden, layers) = Plan::guess_shape(params);
        Plan {
            params,
            method,
            batch: 4.0,
            seq_len: 1024.0,
            hidden,
            layers,
            gradient_checkpointing: true,
        }
    }

    #[test]
    fn qlora_of_a_1b_model_fits_8gb_and_full_finetune_of_7b_does_not() {
        assert!(plan(1.1e9, Method::Qlora).estimate().fits(8.0));
        assert!(!plan(7e9, Method::Full).estimate().fits(8.0));
    }

    #[test]
    fn qlora_needs_less_than_lora() {
        let lora = plan(3e9, Method::Lora).estimate().total_gb();
        let qlora = plan(3e9, Method::Qlora).estimate().total_gb();
        assert!(qlora < lora);
    }
}
