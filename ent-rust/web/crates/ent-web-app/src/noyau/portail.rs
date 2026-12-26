//! Ce que le portail dit de la session (socle 29) : langue de l'accueil, poste partagé, mesure permise. Lu une fois, puis
//! quand un réglage change. Un échec laisse le comportement ordinaire : français, poste personnel, rien de compté.

use ent_types::mise_en_service::EtatModules;
use ent_types::portail_langue::traduire;
use ent_types::portail_perso::SessionPortail;
use leptos::prelude::*;

use super::session;

#[derive(Clone, Copy)]
pub struct Portail {
    pub session: RwSignal<Option<SessionPortail>>,
    version: RwSignal<u32>,
}

impl Portail {
    pub fn rafraichir(&self) {
        self.version.update(|v| *v += 1);
    }

    pub fn langue(&self) -> String {
        self.session
            .with(|s| s.as_ref().map_or_else(|| "fr".into(), |s| s.langue.clone()))
    }

    /// Modules fermés, régimes et lecture seule ; tout est ouvert tant que le serveur n'a rien dit.
    pub fn modules(&self) -> EtatModules {
        self.session
            .with(|s| s.as_ref().map(|s| s.modules.clone()).unwrap_or_default())
    }

    pub fn traduire(&self, fr: &str) -> String {
        traduire(&self.langue(), fr)
    }
}

pub fn use_portail() -> Option<Portail> {
    use_context::<Portail>()
}

/// `connue` : l'identité est lue et la session est complète. `chemin` : la page ouverte, comptée si c'est permis.
pub fn fournir(connue: Signal<bool>, chemin: Memo<String>) -> Portail {
    let p = Portail {
        session: RwSignal::new(None),
        version: RwSignal::new(0),
    };
    provide_context(p);
    let lu = LocalResource::new(move || {
        p.version.track();
        let connue = connue.get();
        async move {
            if connue {
                session::client().portail_session().await.ok()
            } else {
                None
            }
        }
    });
    Effect::new(move |_| {
        if let Some(Some(s)) = lu.get() {
            p.session.set(Some(s));
        }
    });
    // Une panne annoncée en cours de journée doit se voir : relu en changeant de page, au plus toutes les cinq minutes.
    // Jamais sur un minuteur, qui tiendrait la session ouverte sans personne devant l'écran.
    let lu_le = StoredValue::new(chrono::Utc::now());
    Effect::new(move |deja: Option<()>| {
        chemin.track();
        let maintenant = chrono::Utc::now();
        if deja.is_some() && (maintenant - lu_le.get_value()).num_minutes() >= 5 {
            lu_le.set_value(maintenant);
            p.rafraichir();
        }
    });
    let mesure = Memo::new(move |_| p.session.with(|s| s.as_ref().is_some_and(|s| s.mesure)));
    Effect::new(move |_| {
        let c = chemin.get();
        if mesure.get() {
            // Une mesure perdue n'est pas une erreur : rien n'est montré, rien n'est refait.
            leptos::task::spawn_local(async move {
                let ecran = ent_types::portail_perso::ecran_sans_identifiant(&c);
                let _ = session::client().portail_mesurer(ecran).await;
            });
        }
    });
    p
}

/// Poste partagé : sans geste pendant le délai fixé par l'établissement, la session se ferme.
pub fn surveiller_inactivite(p: Portail, fermer: Callback<()>) {
    let minutes = Memo::new(move |_| {
        p.session.with(|s| {
            s.as_ref()
                .and_then(|s| s.poste.as_ref().map(|x| x.inactivite_minutes))
        })
    });
    Effect::new(move |_| {
        let Some(m) = minutes.get() else { return };
        let delai = i64::from(m.max(1)) * 60;
        let restant = StoredValue::new(delai);
        let geste = move || restant.set_value(delai);
        let ecoutes = [
            window_event_listener(leptos::ev::pointerdown, move |_| geste()),
            window_event_listener(leptos::ev::pointermove, move |_| geste()),
        ];
        let clavier = window_event_listener(leptos::ev::keydown, move |_| geste());
        // Mesure sur l'horloge : un onglet en veille ralentit ses minuteurs, pas l'heure.
        let depuis = StoredValue::new(chrono::Utc::now());
        let minuteur = set_interval_with_handle(
            move || {
                let ecoule = (chrono::Utc::now() - depuis.get_value())
                    .num_seconds()
                    .max(0);
                depuis.set_value(chrono::Utc::now());
                let reste = restant.get_value() - ecoule;
                restant.set_value(reste);
                if reste <= 0 {
                    fermer.run(());
                }
            },
            std::time::Duration::from_secs(10),
        )
        .ok();
        on_cleanup(move || {
            for e in ecoutes {
                e.remove();
            }
            clavier.remove();
            if let Some(h) = minuteur {
                h.clear();
            }
        });
    });
}
