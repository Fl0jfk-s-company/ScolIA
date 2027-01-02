//! Inclusion (socle 35) : accueil du module web `/web/inclusion` (tranche W0). La page redemande au serveur les
//! capacités de la personne (`GET /inclusion/mes-acces`) à chaque ouverture : un retrait de droit se voit sans
//! se reconnecter. Les écrans (modèles traduits, paramètres, référents, mes élèves…) arrivent par tranches ;
//! `docs/socles/35_INCLUSION_WEB_CONCEPTION.md`. Aucun lien vers un écran qui n'existe pas encore.

pub mod acces;
pub mod accompagnants;
pub mod accompagnes;
pub mod accompagnes_modele;
pub mod choix_agent;
pub mod confiance;
pub mod convocations;
pub mod convocations_modele;
pub mod dispositifs;
pub mod dispositifs_modele;
pub mod dossiers;
pub mod eleves_amenages;
pub mod eleves_amenages_modele;
pub mod examens;
pub mod liaisons;
pub mod mes_amenagements;
pub mod mes_amenagements_modele;
pub mod modele;
pub mod modeles;
pub mod modeles_modele;
pub mod parametres;
pub mod parametres_modele;
pub mod pilotage;
pub mod pilotage_modele;
pub mod ppre;
pub mod reprise;
pub mod reunions;
pub mod reunions_modele;
pub mod signaler;
pub mod suivi_mesures;
pub mod suivi_modele;

pub use acces::{PageAccesInclusion, PageElevesConfies};
pub use accompagnants::PageAccompagnants;
pub use accompagnes::PageMesAccompagnes;
pub use convocations::PageMesConvocations;
pub use dispositifs::PageDispositifs;
pub use dossiers::{PageASigner, PageAvisInclusion, PageDossiersInclusion};
pub use eleves_amenages::PageElevesAmenages;
pub use examens::PageExamensInclusion;
pub use liaisons::PageLiaisons;
pub use mes_amenagements::PageMesAmenagements;
pub use modeles::PageModelesTraduits;
pub use parametres::PageParametresInclusion;
pub use pilotage::PagePilotageInclusion;
pub use ppre::{PageMesTutores, PagePpreTutorat};
pub use reprise::PageRepriseInclusion;
pub use reunions::{PageMesBilans, PageReunions};
pub use signaler::PageSignalerBesoin;
pub use suivi_mesures::PageSuiviMesures;

use ent_web_ui::{EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::acces_inclusion::AccesInclusion;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{accueil, liens, Accueil};

#[component]
pub fn PageInclusion() -> impl IntoView {
    let acces = LocalResource::new(|| async { session::client().inclusion_mes_acces().await });
    view! {
        <Title text="Inclusion"/>
        <EnTetePage
            surtitre="Accompagnement".to_string()
            titre="Inclusion".to_string()
            sous_titre="Aménagements, accompagnements et dispositifs des élèves.".to_string()
        />
        {move || match acces.get() {
            None => view! { <Squelette lignes=3 libelle="Vérification de vos accès…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| acces.refetch())/> }.into_any(),
            Some(Ok(dto)) => { let dto2 = dto.clone(); match accueil(&AccesInclusion::new(dto)) {
                Accueil::Aucun => view! {
                    <EtatVide
                        titre="Aucun accès à l'inclusion".to_string()
                        message="Votre profil n'a pas d'accès à l'inclusion. Si vous pensez que c'est une erreur, adressez-vous à la direction.".to_string()
                    />
                }.into_any(),
                Accueil::Capacites(phrases) => {
                    let liens = liens(&AccesInclusion::new(dto2));
                    view! {
                    <section aria-labelledby="inc-acces">
                        <h2 id="inc-acces" class="vs-section-titre">"Votre rôle"</h2>
                        <ul>
                            {phrases.into_iter().map(|p| view! { <li>{p}</li> }).collect_view()}
                        </ul>
                        <nav aria-label="Écrans de l'inclusion">
                            <ul>
                                {liens.into_iter().map(|(libelle, href)| view! { <li><a href=href>{libelle}</a></li> }).collect_view()}
                            </ul>
                        </nav>
                    </section>
                }.into_any()},
            }},
        }}
    }
}
