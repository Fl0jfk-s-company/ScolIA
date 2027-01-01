//! « Les enseignants » (`/web/les-enseignants`, socle 6, PRS-70) : l'équipe de mon enfant, ou la mienne si je suis
//! élève. Le serveur choisit les désignations (identité restreinte) ; jamais de coordonnées. Même lecture que les applis.

use ent_types::personnels_equipes::MembreCalculeDto;
use ent_web_api::{Enfant, Moi};
use ent_web_ui::{AccesRefuse, EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn nom(m: &MembreCalculeDto) -> String {
    m.nom
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Membre de l'équipe".to_string())
}

/// « Potions, professeur principal » ; un remplaçant est dit.
fn roles(m: &MembreCalculeDto) -> String {
    let mut sortie: Vec<String> = Vec::new();
    for r in &m.raisons {
        let libelle = r.libelle.clone().filter(|l| !l.trim().is_empty());
        let texte = match r.code.as_str() {
            "suppleant" => {
                libelle.map_or_else(|| "Remplacement".into(), |l| format!("{l} (remplacement)"))
            }
            "responsable_groupe" => {
                libelle.map_or_else(|| "Responsable de groupe".into(), |l| format!("Groupe {l}"))
            }
            "mission" => libelle.unwrap_or_else(|| "Mission".into()),
            _ => libelle.unwrap_or_else(|| "Enseignant".into()),
        };
        if !sortie.contains(&texte) {
            sortie.push(texte);
        }
    }
    sortie.join(", ")
}

/// Les missions (professeur principal, référent…) d'abord : ce sont les personnes à qui s'adresser.
fn trier(mut l: Vec<MembreCalculeDto>) -> Vec<MembreCalculeDto> {
    l.sort_by_key(|m| {
        (
            !m.raisons.iter().any(|r| r.code == "mission"),
            nom(m).to_lowercase(),
        )
    });
    l
}

#[component]
pub fn PageLesEnseignants() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Les enseignants"/>
        <EnTetePage
            titre="Les enseignants".to_string()
            sous_titre="Les personnes qui suivent la scolarité, et à qui s'adresser.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => {
                let d = droits.get();
                if d.portail_famille {
                    view! { <VueFamille/> }.into_any()
                } else if d.mes_absences {
                    view! { <VueEleve moi=moi/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn VueFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant à afficher" message="Aucun enfant n'est lié à votre compte. Contactez le secrétariat."/>
            }.into_any(),
            Some(Ok(l)) => view! { <EquipeEnfants enfants=l/> }.into_any(),
        }}
    }
}

#[component]
fn EquipeEnfants(enfants: Vec<Enfant>) -> impl IntoView {
    let liste = StoredValue::new(enfants.clone());
    let choisi = RwSignal::new(
        enfant_choisi(&enfants, None)
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let eleve = Signal::derive(move || {
        let demande = choisi.get().parse::<Uuid>().ok();
        liste.with_value(|l| enfant_choisi(l, demande))
    });
    view! {
        <ChoixEnfant enfants=enfants choisi=choisi/>
        <Equipe eleve=eleve/>
    }
}

#[component]
fn VueEleve(moi: Moi) -> impl IntoView {
    match moi.eleve_id {
        Some(id) => view! { <Equipe eleve=Signal::derive(move || Some(id))/> }.into_any(),
        None => view! {
            <EtatVide titre="Compte non lié à une fiche élève" message="L'équipe ne peut pas être affichée. Contactez le secrétariat."/>
        }
        .into_any(),
    }
}

#[component]
fn Equipe(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let equipe = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client().equipe_de_l_eleve(e).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        {move || match equipe.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement de l'équipe…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| equipe.refetch())/> }.into_any(),
            Some(Ok(Some(q))) if q.membres.is_empty() => view! {
                <EtatVide titre="Équipe pas encore connue" message="Elle apparaîtra dès que les cours seront attribués."/>
            }.into_any(),
            Some(Ok(Some(q))) => view! {
                <ul class="pile">
                    {trier(q.membres).into_iter().map(|m| view! {
                        <li class="carte"><strong>{nom(&m)}</strong>" : "{roles(&m)}</li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::personnels_equipes::RaisonEquipeDto;

    fn membre(nom: &str, raisons: &[(&str, &str)]) -> MembreCalculeDto {
        MembreCalculeDto {
            agent_id: Uuid::nil(),
            nom: Some(nom.into()),
            fonction_code: None,
            raisons: raisons
                .iter()
                .map(|(c, l)| RaisonEquipeDto {
                    code: (*c).into(),
                    libelle: Some((*l).into()),
                    ref_id: None,
                })
                .collect(),
        }
    }

    #[test]
    fn les_missions_d_abord_et_le_remplacant_est_dit() {
        let l = trier(vec![
            membre("Mme A.", &[("suppleant", "Histoire")]),
            membre("M. Z.", &[("mission", "Professeur principal")]),
        ]);
        assert_eq!(nom(&l[0]), "M. Z.");
        assert_eq!(roles(&l[1]), "Histoire (remplacement)");
    }
}
