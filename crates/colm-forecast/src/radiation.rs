//! Atmospheric thermodynamics and radiation estimation formulas.

/// Stefan-Boltzmann constant (W / (m^2 * K^4))
pub const STEFAN_BOLTZMANN: f64 = 5.670374e-8;

/// Standard forcing step variables formatted for CoLM.
#[derive(Debug, Clone, PartialEq)]
pub struct ForcingStep {
    pub t_air: f32,   // Near surface air temperature [K]
    pub q_air: f32,   // Near surface specific humidity [kg/kg]
    pub p_surf: f32,  // Surface pressure [Pa]
    pub precip: f32,  // Precipitation rate [kg/(m^2*s)]
    pub wind: f32,    // Scalar wind speed [m/s]
    pub sw_down: f32, // Downward shortwave solar flux [W/m^2]
    pub lw_down: f32, // Downward longwave thermal flux [W/m^2]
}

/// Convert surface weather variables into CoLM-compliant forcing variables.
///
/// Computes specific humidity from dew point and surface pressure,
/// and estimates downward longwave radiation via Brutsaert's formulation
/// with cloud cover emissivity correction.
pub fn calculate_forcing_step(
    t_c: f64,         // 2m temperature [degC]
    t_dew_c: f64,     // 2m dew point temperature [degC]
    p_hpa: f64,       // Surface pressure [hPa]
    precip_mm_h: f64, // Precipitation [mm/h]
    wind_ms: f64,     // 10m Wind speed [m/s]
    sw_w_m2: f64,     // Downward shortwave radiation [W/m^2]
    cloud_pct: f64,   // Total cloud cover [0.0 - 100.0 %]
) -> ForcingStep {
    let t_k = t_c + 273.15;
    let p_pa = p_hpa * 100.0;

    // 1. Vapor pressure e (hPa) via Magnus-Tetens approximation
    let e = 6.112 * ((17.67 * t_dew_c) / (t_dew_c + 243.5)).exp();

    // Specific humidity q (kg/kg): q = 0.622 * e / (p - 0.378 * e)
    let denom = (p_hpa - 0.378 * e).max(1.0);
    let q = ((0.622 * e) / denom).clamp(1e-6, 0.1);

    // 2. Downward longwave radiation (W/m^2) via Brutsaert clear-sky emissivity + cloud correction
    // eps_clear = 1.24 * (e / t_k)^(1/7) where e is in hPa, t_k in K
    let eps_clear = (1.24 * (e / t_k.max(100.0)).powf(1.0 / 7.0)).clamp(0.4, 1.0);
    let c = (cloud_pct / 100.0).clamp(0.0, 1.0);
    // Overcast cloud emissivity ~ 0.96 (or 0.97)
    let eps_all = (eps_clear * (1.0 - c * c) + 0.96 * (c * c)).clamp(0.5, 1.0);
    let lw = eps_all * STEFAN_BOLTZMANN * t_k.powi(4);

    ForcingStep {
        t_air: t_k as f32,
        q_air: q as f32,
        p_surf: p_pa as f32,
        precip: (precip_mm_h / 3600.0).max(0.0) as f32,
        wind: wind_ms.max(0.0) as f32,
        sw_down: sw_w_m2.max(0.0) as f32,
        lw_down: lw.max(50.0) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_forcing_step_values() {
        let step = calculate_forcing_step(
            20.0,    // 20 C
            10.0,    // 10 C dew point
            1013.25, // 1 atm
            3.6,     // 3.6 mm/h = 0.001 kg/m2/s
            5.0,     // 5 m/s
            500.0,   // 500 W/m2
            50.0,    // 50% cloud
        );

        assert!((step.t_air - 293.15).abs() < 1e-4);
        assert!((step.p_surf - 101325.0).abs() < 1e-2);
        assert!((step.precip - 0.001).abs() < 1e-6);
        assert!((step.wind - 5.0).abs() < 1e-4);
        assert!((step.sw_down - 500.0).abs() < 1e-4);
        // Specific humidity should be around 0.007 ~ 0.008 kg/kg
        assert!(step.q_air > 0.005 && step.q_air < 0.010);
        // Longwave radiation at 20C (293K) should be between 280 and 420 W/m2
        assert!(step.lw_down > 280.0 && step.lw_down < 420.0);
    }
}
