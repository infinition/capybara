//! Le dessin suit les gestes sans envoyer de commandes à l'encodeur.
#[derive(Default)]
struct Ressort {
    position: f32,
    vitesse: f32,
}

impl Ressort {
    /// Solution exacte du ressort amorti sur une durée dt, cible fixe.
    fn avancer(&mut self, cible: f32, dt: f32, pulsation: f32, amortissement: f32) -> bool {
        let ecart = self.position - cible;
        if ecart.abs() < 0.001 && self.vitesse.abs() < 0.04 {
            self.position = cible;
            self.vitesse = 0.;
            return false;
        }
        let a = pulsation * amortissement;
        let b = pulsation * (1. - amortissement * amortissement).sqrt();
        let (sin, cos) = (b * dt).sin_cos();
        let facteur = (-a * dt).exp();
        self.position = cible + facteur * (ecart * cos + (self.vitesse + a * ecart) * sin / b);
        self.vitesse = facteur
            * (self.vitesse * cos - (a * self.vitesse + pulsation * pulsation * ecart) * sin / b);
        true
    }
}

#[derive(Default)]
pub(super) struct Molette {
    rotation: Ressort,
    appui: Ressort,
    precedent: Option<f64>,
    fin_clic: f64,
}

impl Molette {
    pub fn angle(&self) -> f32 {
        self.rotation.position
    }
    pub fn profondeur(&self) -> f32 {
        self.appui.position.clamp(0., 1.05)
    }

    pub fn tourner(&mut self, crans: i32) {
        // Les stries sont périodiques. Ramener la cible à zéro conserve
        // la phase visible, y compris pendant une inversion de sens.
        let pas = crans.clamp(-2, 2) as f32;
        self.rotation.position -= pas;
        if self.rotation.position.abs() > 2.5 {
            self.rotation.position -=
                self.rotation.position.trunc() - self.rotation.position.signum();
        }
    }

    pub fn avancer(
        &mut self,
        maintenant: f64,
        tenue: bool,
        reste: f32,
        appuye: bool,
        clic: bool,
    ) -> bool {
        let avant = self.precedent.replace(maintenant).unwrap_or(maintenant);
        let dt = match (maintenant - avant) as f32 {
            attente if attente > 0.25 => 1. / 60.,
            temps => temps.max(0.),
        };
        let rotation = if tenue {
            // L'ancre appartient au geste, y compris si le sens vient de changer.
            // Le retour au repos n'envoie aucun cran supplémentaire.
            let position = reste - 0.038 * (std::f32::consts::TAU * reste).sin();
            let change = self.rotation.position != position;
            self.rotation.position = position;
            self.rotation.vitesse = 0.;
            change
        } else {
            self.rotation.avancer(0., dt, 24., 0.75)
        };
        if clic {
            self.fin_clic = maintenant + 0.085;
        }
        let presse = appuye || maintenant < self.fin_clic;
        let translation = if presse {
            self.appui.avancer(1., dt, 35., 0.76)
        } else {
            self.appui.avancer(0., dt, 34., 0.65)
        };
        rotation || translation || maintenant < self.fin_clic
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regression_retour_au_dernier_cran_transmis() {
        use crate::molette::{Entree, Geste};
        for sens in [-1., 1.] {
            let mut geste = Geste::default();
            let mut m = Molette::default();
            let mut total = 0;
            for (passe, y) in [0., 12., 20., 8.].into_iter().enumerate() {
                let t = passe as f64 / 60.;
                let s = geste.avancer(
                    Entree {
                        appui: true,
                        relache: false,
                        clic: false,
                        y: Some(y * sens),
                        maintenant: t,
                        passe: passe as u64,
                    },
                    16.,
                );
                total += s.crans;
                m.avancer(t, geste.tourne(), geste.reste(16.), false, false);
                if passe == 1 {
                    assert_eq!(total, 0);
                    let avant = m.angle() * sens;
                    m.avancer(t + 0.01, false, 0., false, false);
                    assert!(m.angle() * sens < avant && m.angle() * sens > 0.);
                }
            }
            assert_eq!(total, sens as i32);
            assert!(m.angle() * sens < 0.);
            let avant = m.angle().abs();
            m.avancer(0.07, false, 0., false, false);
            assert!(m.angle().abs() < avant);
        }
    }

    #[test]
    fn meme_phase_a_30_60_et_120_hz() {
        let phase = |hz: u32| {
            let mut m = Molette::default();
            m.avancer(0., false, 0., false, false);
            m.tourner(1);
            for i in 1..=hz / 10 {
                m.avancer(i as f64 / hz as f64, false, 0., false, false);
            }
            m.angle()
        };
        assert!((phase(30) - phase(120)).abs() < 0.0001);
        assert!((phase(60) - phase(120)).abs() < 0.0001);
        assert!(phase(60) < 0. && phase(60) > -0.5);
    }
    #[test]
    fn arret_exact_apres_glissement_et_appui() {
        let mut m = Molette::default();
        m.avancer(0., true, 0.28, false, false);
        assert!(m.angle() > 0.2 && m.angle() < 0.28);
        m.avancer(0.02, false, 0., false, true);
        m.avancer(0.08, false, 0., false, false);
        assert!(m.profondeur() > 0.7);
        for i in 5..=50 {
            m.avancer(i as f64 * 0.02, false, 0., false, false);
        }
        assert!(!m.avancer(1.02, false, 0., false, false));
        assert_eq!((m.angle(), m.profondeur()), (0., 0.));
    }
}
