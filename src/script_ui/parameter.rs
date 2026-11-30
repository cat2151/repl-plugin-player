use super::Binding;
use crate::i18n::t;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub fingerprint: Value,
    pub min: f64,
    pub max: f64,
    pub discrete: bool,
    pub readonly: bool,
    pub value: f64,
}

pub trait Parameters {
    fn parameter(&mut self, binding: &Binding) -> Result<Parameter, String>;
    fn set(&mut self, binding: &Binding, value: f64) -> Result<(), String>;
}

impl Parameters for crate::control::Control {
    fn parameter(&mut self, binding: &Binding) -> Result<Parameter, String> {
        let info = self.parameter_safety(binding.instance, binding.parameter)?;
        let value = self.eval(
            &format!(
                "uapmd.instance({}).getParameterValue({})",
                binding.instance, binding.parameter
            ),
            "script UI read",
        )?;
        let value: f64 = serde_json::from_str(&value).map_err(|e| e.to_string())?;
        let min = info["min"].as_f64().ok_or(t("ui_metadata"))?;
        let max = info["max"].as_f64().ok_or(t("ui_metadata"))?;
        if !min.is_finite()
            || !max.is_finite()
            || min >= max
            || !value.is_finite()
            || value < min
            || value > max
        {
            return Err(t("ui_metadata").into());
        }
        Ok(Parameter {
            min,
            max,
            value,
            readonly: info["readonly"] != false,
            discrete: info["discrete"] == true,
            fingerprint: info,
        })
    }
    fn set(&mut self, binding: &Binding, value: f64) -> Result<(), String> {
        let current = self.parameter(binding)?;
        if current.readonly
            || !value.is_finite()
            || value < current.min
            || value > current.max
            || (current.discrete && value.fract() != 0.0)
        {
            return Err(t("ui_metadata").into());
        }
        self.eval(
            &format!(
                "uapmd.instance({}).setParameterValue({}, {})",
                binding.instance, binding.parameter, value
            ),
            "script UI write",
        )?;
        Ok(())
    }
}
