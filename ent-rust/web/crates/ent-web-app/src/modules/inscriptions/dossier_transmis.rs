//! `/web/dossier-transmis` (public) : l'établissement d'accueil ouvre son lien court et télécharge le dossier (INS-74).

use ent_web_api::{ClientAccueilPublic, JetonAvisExterneBody};
use ent_web_ui::{Alerte, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageDossierTransmis() -> impl IntoView {
    let requete = use_query_map();
    let acces = RwSignal::new(None::<Option<(Option<Uuid>, Uuid, String)>>);
    Effect::new(move |_| {
        let lire = |c: &str| requete.with(|q| q.get(c));
        let etab = lire("etab").and_then(|e| e.trim().parse::<Uuid>().ok());
        let id = lire("d").and_then(|e| e.trim().parse::<Uuid>().ok());
        acces.set(Some(id.zip(lire("t")).map(|(id, t)| (etab, id, t))));
    });
    view! {
        <Title text="Dossier scolaire transmis"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Dossier scolaire transmis"</h1>
            {move || match acces.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(None) => view! { <Alerte niveau=Niveau::Erreur titre="Ce lien est incomplet."/> }.into_any(),
                Some(Some((etab, id, jeton))) => view! { <Contenu etab=etab id=id jeton=jeton/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Contenu(etab: Option<Uuid>, id: Uuid, jeton: String) -> impl IntoView {
    let jeton = StoredValue::new(jeton);
    let demande = LocalResource::new(move || {
        let c = ClientAccueilPublic {
            base: String::new(),
            etab,
        };
        let b = JetonAvisExterneBody {
            id,
            jeton: jeton.get_value(),
        };
        async move { c.consulter_transmission(&b).await }
    });
    // Route publique, servie directement : pas de session, donc pas le relais `/web/api`.
    let archive_publique = StoredValue::new({
        let etab = etab.map(|e| format!("&etab={e}")).unwrap_or_default();
        format!(
            "/public/transmission/archive?d={id}&t={}{etab}",
            jeton.get_value()
        )
    });
    view! {
        {move || match demande.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(d)) => view! {
                <p>{format!("{} vous transmet le dossier scolaire de {}.", d.etablissement, d.eleve)}</p>
                <ul class="liste">{d.titres.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                <p><a href=archive_publique.get_value() rel="external" download="dossier-scolaire.zip">"Télécharger le dossier"</a></p>
                <p class="texte-attenue">{format!("Lien valable jusqu'au {}.", date_heure_paris(d.expire_le))}</p>
            }.into_any(),
        }}
    }
}
