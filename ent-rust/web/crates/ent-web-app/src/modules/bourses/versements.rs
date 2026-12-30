//! `/web/bourses/versements` : les versements de bourse de tout l'établissement (`GET /bourses/echeances`), par état et par
//! trimestre, pour que la comptabilité voie d'un coup d'œil ce qui reste à verser et à qui, sans ouvrir les dossiers un par un.
//! Le geste de versement (date, référence, définitif) est celui de la fiche du dossier ; le serveur décide des droits.

use ent_web_api::{ApiError, EcheanceBourse};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{euros, NOMS_TRIMESTRES};
use super::personnel::Echeance;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_VERSEMENTS: &str = "/web/bourses/versements";

/// « Dupont Léa » ; sans nom (élève supprimé), on le dit plutôt que de laisser une ligne muette.
pub fn nom_eleve(e: &EcheanceBourse) -> String {
    match (&e.eleve_nom, &e.eleve_prenom) {
        (Some(n), Some(p)) => format!("{n} {p}"),
        (Some(n), None) => n.clone(),
        (None, Some(p)) => p.clone(),
        (None, None) => "Élève inconnu".to_string(),
    }
}

/// Total des échéances affichées, pour dire « 3 versements, 1 250 € » en tête de liste.
pub fn total_centimes(l: &[EcheanceBourse]) -> i64 {
    l.iter().map(|e| e.montant_centimes).sum()
}

/// Le serveur rend 500 lignes au plus : au-delà, on ne présente pas la somme affichée comme le total.
pub fn resume(l: &[EcheanceBourse]) -> String {
    let total = euros(total_centimes(l));
    if l.len() >= LIMITE_LISTE {
        format!("Les {LIMITE_LISTE} premiers versements seulement ({total} pour ceux affichés) : filtrez par trimestre.")
    } else {
        format!("{} versement(s), {total} au total.", l.len())
    }
}

const LIMITE_LISTE: usize = 500;

#[component]
pub fn PageVersementsBourses() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Versements de bourses"/>
        <EnTetePage
            surtitre="Bourses".to_string()
            titre="Versements de bourses".to_string()
            sous_titre="Ce qui reste à verser aux familles, par trimestre. L'enregistrement d'un versement est définitif.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/><Reliquats/> }.into_any(),
        }}
        <p><a href=super::ADRESSE_BOURSES>"← Bourses"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let statut = RwSignal::new("prevue".to_string());
    let trimestre = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let s = statut.get();
        let t = trimestre.get().parse::<i16>().ok();
        async move {
            session::client()
                .bourses_echeances_liste((!s.is_empty()).then_some(s.as_str()), t)
                .await
        }
    });
    let etats = vec![
        ("prevue".to_string(), "À verser".to_string()),
        ("versee".to_string(), "Versés".to_string()),
        ("annulee".to_string(), "Annulés".to_string()),
        (String::new(), "Tous".to_string()),
    ];
    let trimestres = std::iter::once((String::new(), "Tous les trimestres".to_string()))
        .chain(
            NOMS_TRIMESTRES
                .iter()
                .enumerate()
                .map(|(i, n)| ((i + 1).to_string(), (*n).to_string())),
        )
        .collect::<Vec<_>>();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="fgc-filtres">
            <Selection id="brs-vers-statut" libelle="État" valeur=statut options=etats/>
            <Selection id="brs-vers-trim" libelle="Trimestre" valeur=trimestre options=trimestres/>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des versements…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer les bourses."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun versement" message="Aucun versement ne correspond à ce filtre."/>
            }.into_any(),
            Some(Ok(l)) => {
                let resume = resume(&l);
                view! {
                    <p>{resume}</p>
                    {l.into_iter().map(|e| {
                        let nom = nom_eleve(&e);
                        view! {
                            <section class="fgc-section">
                                <h2 class="vs-section-titre">{nom}</h2>
                                <Echeance echeance=e ecriture=ecriture/>
                            </section>
                        }
                    }).collect_view()}
                }.into_any()
            }
        }}
    }
}

/// Bourse en déduction plus grande que la cantine et l'internat : le reste revient à la famille.
#[component]
fn Reliquats() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let annee = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move {
            match a {
                Some(a) => Some(session::client().bourses_reliquats(&a).await),
                None => None,
            }
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="brs-reliquats">
            <h2 id="brs-reliquats" class="vs-section-titre">"Reliquats à rendre aux familles"</h2>
            <p>"Quand une bourse dépasse la cantine et l'internat facturés, le reste se porte en crédit à partir de juillet ; il se rembourse ensuite depuis le recouvrement."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="brs-rel-annee".to_string() libelle="Année scolaire (2030-2031)".to_string() valeur=saisie requis=false/>
            <Bouton variante=Variante::Secondaire
                on_click=Callback::new(move |_| annee.set(Some(saisie.get_untracked().trim().to_string())))>"Calculer"</Bouton>
            {move || match liste.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun reliquat" message="Rien à rendre pour cette année."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| {
                    let id = r.dossier_id;
                    let un_foyer = r.foyer_id.is_some();
                    view! {
                        <div class="pile carte">
                            <p><strong>{r.eleve.clone()}</strong>{format!(" : bourse {}, déduite {}, déjà créditée {}, reste {}",
                                euros(r.accorde_centimes), euros(r.deduit_centimes), euros(r.deja_credite_centimes), euros(r.reliquat_centimes))}</p>
                            {(r.reliquat_centimes > 0 && !un_foyer).then(|| view! {
                                <p class="texte-attenue">"Plusieurs foyers ou aucune déduction : saisissez le crédit dans le recouvrement en choisissant le bénéficiaire."</p>
                            })}
                            {(r.reliquat_centimes > 0 && un_foyer).then(|| view! {
                                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                                    on_click=Callback::new(move |_| {
                                        let a = annee.get_untracked().unwrap_or_default();
                                        ecriture.lancer(async move {
                                            session::client().bourses_reliquat_crediter(id, &a).await?;
                                            Ok("Reliquat porté en crédit.".to_string())
                                        });
                                    })>"Porter en crédit"</Bouton>
                            })}
                        </div>
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn echeance(prenom: Option<&str>, nom: Option<&str>, montant: i64) -> EcheanceBourse {
        EcheanceBourse {
            id: Uuid::from_u128(1),
            dossier_id: Uuid::from_u128(2),
            trimestre: 1,
            montant_centimes: montant,
            statut: "prevue".into(),
            versee_le: None,
            reference_versement: None,
            eleve_prenom: prenom.map(Into::into),
            eleve_nom: nom.map(Into::into),
        }
    }

    #[test]
    fn nom_et_total_des_versements() {
        assert_eq!(
            nom_eleve(&echeance(Some("Léa"), Some("Dupont"), 1)),
            "Dupont Léa"
        );
        assert_eq!(nom_eleve(&echeance(None, None, 1)), "Élève inconnu");
        let l = [echeance(None, None, 12_500), echeance(None, None, 500)];
        assert_eq!(total_centimes(&l), 13_000);
        assert!(resume(&l).starts_with("2 versement(s)"));
        let plein = vec![echeance(None, None, 100); 500];
        assert!(resume(&plein).contains("filtrez par trimestre"));
    }
}
