use crate::GaError;

const MEASUREMENT_ID_PREFIX: &str = "G-";
const MIN_MEASUREMENT_ID_SUFFIX_LEN: usize = 4;
const MAX_MEASUREMENT_ID_SUFFIX_LEN: usize = 32;
const MAX_MEASUREMENT_ID_LEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GaConfig {
    measurement_id: String,
    debug_mode: bool,
}

impl GaConfig {
    pub fn new(measurement_id: impl Into<String>) -> Result<Self, GaError> {
        let measurement_id = measurement_id.into();
        validate_measurement_id(&measurement_id)?;
        Ok(Self {
            measurement_id,
            debug_mode: false,
        })
    }

    pub fn with_debug_mode(mut self, debug_mode: bool) -> Self {
        self.debug_mode = debug_mode;
        self
    }

    pub fn measurement_id(&self) -> &str {
        &self.measurement_id
    }

    pub fn measurement_suffix(&self) -> &str {
        self.measurement_id
            .strip_prefix(MEASUREMENT_ID_PREFIX)
            .unwrap_or(&self.measurement_id)
    }

    pub fn debug_mode(&self) -> bool {
        self.debug_mode
    }
}

pub fn validate_measurement_id(value: &str) -> Result<(), GaError> {
    let Some(suffix) = value.strip_prefix(MEASUREMENT_ID_PREFIX) else {
        return Err(GaError::Validation(
            "Analytics Measurement ID 必须以 G- 开头".to_owned(),
        ));
    };
    if value.len() > MAX_MEASUREMENT_ID_LEN
        || !(MIN_MEASUREMENT_ID_SUFFIX_LEN..=MAX_MEASUREMENT_ID_SUFFIX_LEN).contains(&suffix.len())
        || !suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(GaError::Validation(
            "Analytics Measurement ID 格式无效".to_owned(),
        ));
    }
    Ok(())
}
