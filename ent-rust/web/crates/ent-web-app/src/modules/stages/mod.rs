//! **Stages** (socle 39, lot ST1 (a)) : périodes de stage, carnet d'organismes, réglages de l'établissement.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Stages (périodes, organismes, réglages) | `/web/stages` | `stages.lire`, `stages.periodes.gerer`, `stages.organismes.gerer`, `stages.parametrer` |
//! | Dossiers de stage (liste, ouverture) | `/web/stages` (section Dossiers) | `stages.lire`, `stages.preparer` |
//! | Fiche d'un dossier (exigences, horaires, activités, historique) | `/web/stages/dossiers/:id` | idem ; écrire : `stages.preparer` |
//! | Mes conventions (télécharger, recevoir mon lien) | `/web/stages/mes-conventions` | élève, responsables |
//! | Signature par lien personnel | `/web/signature-stage/:jeton` | toute partie, sans compte |
//! | Suivi des stages (signalements, évaluation) | `/web/stages/suivis[/:id]` | référent, `stages.lire`, `stages.preparer` |
//! | Pilotage (tableau, export, organismes connus) | `/web/stages/pilotage` | lecture des stages ; export : `stages.preparer` |
//! | Journal de recherche | `/web/stages/recherche[/:eleve]` | élève, responsables, équipe |
//! | Collège, seconde, immersion (suivi d'une période, conventions importées) | `/web/stages/college` | `stages.preparer`, `stages.lire`, professeur principal, référent |
//! | Offres et candidatures | `/web/stages/offres` | tout compte (dépôt) ; validation : `stages.organismes.gerer` |
//! | Avenants | `/web/stages/avenants` | famille, élève (demande) ; `stages.preparer` (décision) |
//! | Accueil au lycée des élèves sans lieu | `/web/stages/accueil` | `stages.preparer`, `stages.periodes.gerer` |
//! | Reprise de l'ancien module | `/web/stages/reprise` | `stages.periodes.gerer` et `stages.organismes.gerer` |
//! | Lien du tuteur | `/web/suivi-stage/:jeton` | le tuteur, sans compte |
//! | Fiche d'un organisme (adresse, état, sites, contacts) | `/web/stages/organismes/:id` | idem ; les contacts : `stages.organismes.gerer` seul |
//!
//! Règles d'écran : le serveur décide des droits, du verrou de version (un conflit est dit, jamais écrasé), des
//! transitions d'une période (prévue → publiée → close), du contrôle du SIRET et de l'activation d'un dispositif ;
//! l'écran affiche son refus tel quel. Les contacts sont des personnes extérieures : lisibles des seuls porteurs de
//! `stages.organismes.gerer`, jamais copiés ailleurs. L'état « interdit » est une décision de la direction : l'écran
//! le propose, le serveur tranche. Les conventions, tuteurs et suivis viennent dans les lots suivants.

mod abri;
mod accueil;
mod allocation;
mod attestation;
mod avenants;
mod college;
mod convention;
mod dossier;
mod dossiers;
mod fichier;
mod incidents;
mod mes_conventions;
mod mobilite;
pub mod modele;
pub mod modele_dossier;
mod offres;
mod organisme;
mod periodes;
mod pilotage;
mod reglages;
mod reglementaire;
mod reprise;
mod signature_lien;
mod suivi;
mod visites;

/// Refus de saisie affiché dans la fenêtre : celui de la page resterait caché derrière elle.
#[component]
fn ErreurSaisie(ecriture: crate::noyau::ecriture::Ecriture) -> impl IntoView {
    view! {
        {move || ecriture.erreur.get().map(|m| view! {
            <ent_web_ui::Alerte niveau=ent_web_ui::Niveau::Erreur titre=m/>
        })}
    }
}

use ent_web_ui::{EnTetePage, OptionSegment, Segmente, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

pub use accueil::PageAccueil;
pub use allocation::PageAllocation;
pub use attestation::PageSemaines;
pub use avenants::PageAvenants;
pub use college::PageCollege;
pub use dossier::PageDossier;
use dossiers::SectionDossiers;
pub use mes_conventions::PageMesConventions;
pub use offres::PageOffres;
pub use organisme::PageOrganisme;
use periodes::SectionPeriodes;
pub use pilotage::{PageJournalRecherche, PagePilotage, PageRecherche};
use reglages::SectionReglages;
pub use reprise::PageReprise;
pub use signature_lien::PageSignatureLien;
pub use suivi::{PageLienTuteur, PageSuivi, PageSuivis};
pub use visites::PageVisites;

use crate::noyau::coquille::use_droits_moteur;

/// Sections offertes selon le moteur de droits (`a` répond à « a-t-il cette action ? »).
pub fn sections_stages(a: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
    let lire = a("stages.lire");
    let mut v = Vec::new();
    if lire || a("stages.preparer") {
        v.push(("dossiers", "Dossiers"));
    }
    if lire || a("stages.periodes.gerer") {
        v.push(("periodes", "Périodes"));
    }
    if lire || a("stages.organismes.gerer") {
        v.push(("organismes", "Organismes"));
    }
    if lire || a("stages.parametrer") {
        v.push(("reglages", "Réglages"));
    }
    v
}

#[component]
pub fn PageStages() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("dossiers".to_string());
    let offertes = Memo::new(move |_| {
        let m = moteur.get();
        // Le serveur ne lit les stages qu'à l'échelle de l'établissement : une portée « mes classes »
        // ne donnerait que des onglets refusés.
        sections_stages(|a| m.a_etablissement(a))
    });
    Effect::new(move |_| {
        let o = offertes.get();
        let choisie = section.get_untracked();
        if let Some((premiere, _)) = o.first() {
            if !o.iter().any(|(c, _)| *c == choisie) {
                section.set((*premiere).to_string());
            }
        }
    });
    view! {
        <Title text="Stages"/>
        <EnTetePage
            surtitre="Parcours de l'élève".to_string()
            titre="Stages".to_string()
            sous_titre="Les périodes de stage, le carnet des organismes d'accueil et les réglages de l'établissement.".to_string()
        />
        {move || {
            let o = offertes.get();
            if o.is_empty() {
                view! {
                    {move || moteur.get().a_etablissement("sante.saisir").then(|| view! { <reglementaire::SectionAptitudes/> })}
                    {move || if moteur.get().charge() {
                        view! {
                            <p>"La gestion des périodes et des organismes est réservée à qui s'occupe des stages."</p>
                            <p><a href=crate::noyau::navigation::SUIVI_STAGES>"Suivi des stages dont vous êtes référent"</a></p>
                        }.into_any()
                    } else {
                        view! { <Squelette lignes=3 libelle="Chargement des stages…"/> }.into_any()
                    }}
                    <p><a href=crate::noyau::navigation::MES_CONVENTIONS_STAGE>"Mes conventions de stage"</a></p>
                }.into_any()
            } else {
                let opts: Vec<OptionSegment> = o.iter().map(|(c, l)| OptionSegment::new(*c, *l)).collect();
                view! {
                    {move || moteur.get().a_etablissement("stages.lire").then(|| view! {
                        <p><a href="/web/stages/pilotage">"Pilotage : classes, élèves sans stage, organismes"</a></p>
                    })}
                    <p><a href="/web/stages/offres">"Offres de stage et candidatures"</a></p>
                    <p><a href="/web/stages/avenants">"Avenants aux conventions"</a></p>
                    {move || moteur.get().a_etablissement("stages.preparer").then(|| view! {
                        <p><a href="/web/stages/accueil">"Élèves sans lieu de stage accueillis au lycée"</a></p>
                    })}
                    {move || (moteur.get().a_etablissement("stages.periodes.gerer") && moteur.get().a_etablissement("stages.organismes.gerer")).then(|| view! {
                        <p><a href="/web/stages/reprise">"Reprendre les stages de l'ancien outil"</a></p>
                    })}
                    <p><a href="/web/stages/college">"Collège, seconde et immersion : qui a trouvé, conventions importées"</a></p>
                    {move || moteur.get().a_etablissement("stages.preparer").then(|| view! { <reglementaire::SectionParapheur/> })}
                    {move || moteur.get().a_etablissement("sante.saisir").then(|| view! { <reglementaire::SectionAptitudes/> })}
                    <Segmente nom="stg-section" legende="Section" options=opts valeur=section/>
                    {move || {
                        let choisie = section.get();
                        let permise = offertes.get().iter().any(|(c, _)| *c == choisie);
                        match choisie.as_str() {
                            "dossiers" if permise => view! { <SectionDossiers/> }.into_any(),
                            "periodes" if permise => view! { <SectionPeriodes/> }.into_any(),
                            "organismes" if permise => view! { <organisme::SectionOrganismes/> }.into_any(),
                            "reglages" if permise => view! { <SectionReglages/> }.into_any(),
                            _ => view! { <Squelette lignes=2 libelle="Chargement de la section…"/> }.into_any(),
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_selon_les_droits() {
        assert!(sections_stages(|_| false).is_empty());
        let lecteur = sections_stages(|a| a == "stages.lire");
        assert_eq!(lecteur.len(), 4);
        let secretariat = sections_stages(|a| a == "stages.preparer");
        assert_eq!(
            secretariat.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            ["dossiers"]
        );
        let ddfpt =
            sections_stages(|a| a == "stages.periodes.gerer" || a == "stages.organismes.gerer");
        assert_eq!(
            ddfpt.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            ["periodes", "organismes"]
        );
        let direction = sections_stages(|a| a == "stages.parametrer");
        assert_eq!(
            direction.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            ["reglages"]
        );
    }
}
