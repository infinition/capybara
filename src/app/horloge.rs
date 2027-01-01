//! L'horloge civile inclut la veille sur les trois systèmes. Instant sert
//! toujours à cadencer le processeur, y compris les petites saccades.
use std::time::{Duration, SystemTime};

#[derive(Default)]
pub(super) struct Veille(Option<SystemTime>);

impl Veille {
    pub fn intervalle(&mut self, maintenant: SystemTime, temps_reel: bool) -> Option<Duration> {
        let avant = std::mem::replace(&mut self.0, temps_reel.then_some(maintenant))?;
        let delta = maintenant.duration_since(avant).ok()?;
        (temps_reel && delta.as_secs_f64() > super::RATTRAPAGE_MAX_S).then_some(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn veille_comptee_une_fois_et_saccades_ignorees() {
        let mut v = Veille::default();
        let t = SystemTime::UNIX_EPOCH;
        let s = Duration::from_secs;
        assert_eq!(v.intervalle(t, true), None);
        assert_eq!(v.intervalle(t + s(2), true), None);
        assert_eq!(v.intervalle(t + s(28802), true), Some(s(28800)));
        assert_eq!(v.intervalle(t + s(28802), true), None);
        assert_eq!(v.intervalle(t, true), None);
    }
    #[test]
    fn aucune_avance_en_pause_ou_apres_changement_de_vitesse() {
        let mut v = Veille::default();
        for (i, actif) in [true, false, false, true].into_iter().enumerate() {
            assert_eq!(
                v.intervalle(
                    SystemTime::UNIX_EPOCH + Duration::from_secs(i as u64 * 60),
                    actif
                ),
                None
            );
        }
    }
}
