//! Facturation du périscolaire (socle 43, PS6) : `/web/periscolaire/facturation`. L'écran met en facturation les
//! lignes en attente (aucun montant n'est calculé ici : le socle 24 reste l'autorité) et délivre l'attestation de
//! présence d'un élève sur une période. Le serveur refuse ce que le profil n'a pas le droit de faire.

use chrono::{Datelike, NaiveDate};
use ent_types::finances::ArticleDto;
use ent_types::periscolaire::{LigneAFacturerDto, ResultatFacturationDto};
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Motif d'un refus de mise en facturation, en clair.
pub(crate) fn libelle_refus(code: &str) -> &'static str {
    match code {
        "payeur_manquant" => "aucun payeur désigné pour l'élève",
        "eleve_inconnu" => "élève introuvable",
        "refusee" => "refusée par la facturation",
        _ => "refusée",
    }
}

/// Phrase de compte rendu après une mise en facturation.
pub(crate) fn phrase_resultat(r: &ResultatFacturationDto) -> String {
    let mut p = format!(
        "{} ligne(s) mise(s) en facturation, {} déjà présente(s)",
        r.facturees, r.deja_presentes
    );
    if !r.refusees.is_empty() {
        let motifs: Vec<String> = r
            .refusees
            .iter()
            .map(|x| libelle_refus(&x.code).to_string())
            .collect();
        p.push_str(&format!(
            ", {} refusée(s) ({}). Corrigez puis relancez : rien n'est facturé deux fois",
            r.refusees.len(),
            motifs.join(" ; ")
        ));
    }
    p.push('.');
    p
}

/// Lignes encore à facturer : `consommee` dit qu'une ligne est **déjà** passée en facturation.
pub(crate) fn en_attente(lignes: Vec<LigneAFacturerDto>) -> Vec<LigneAFacturerDto> {
    lignes.into_iter().filter(|x| !x.consommee).collect()
}

/// 1er septembre de l'année scolaire en cours : début proposé de l'attestation.
pub(crate) fn debut_annee_scolaire(jour: NaiveDate) -> NaiveDate {
    let an = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    NaiveDate::from_ymd_opt(an, 9, 1).unwrap_or(jour)
}

/// Montant d'une ligne en euros, virgule décimale.
pub(crate) fn euros(c: i64) -> String {
    format!("{},{:02} €", c / 100, (c % 100).abs())
}

#[component]
pub fn PageFacturationPeriscolaire() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Facturation périscolaire"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Facturation périscolaire".to_string()
            sous_titre="Mettre en facturation les activités suivies et délivrer les attestations de présence.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_lire_periscolaire() => {
                view! { <AccesRefuse message="La facturation du périscolaire n'est pas ouverte à votre profil."/> }.into_any()
            }
            // Facturer demande les deux droits de gestion ; l'attestation, la seule lecture du périscolaire.
            Some(Ok(_)) => {
                let facturer = moteur.get().peut_gerer_periscolaire() && moteur.get().peut_gerer_facturation();
                view! {
                    {facturer.then(|| view! { <Corps/> })}
                    <Attestation/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Corps() -> impl IntoView {
    let lignes = LocalResource::new(|| async { session::client().periscolaire_a_facturer().await });
    let articles = LocalResource::new(|| async { session::client().articles_finances().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lignes.refetch()));
    let article = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="per-section" aria-labelledby="pf-lignes">
            <h2 id="pf-lignes" class="vs-section-titre">"Lignes en attente de facturation"</h2>
            {move || match lignes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let a_facturer = en_attente(l);
                    if a_facturer.is_empty() {
                        return view! { <EtatVide titre="Rien à facturer" message="Aucune activité suivie n'attend sa mise en facturation."/> }.into_any();
                    }
                    let total: i64 = a_facturer.iter().map(|x| i64::from(x.montant_centimes)).sum();
                    view! {
                        <p>{format!("{} ligne(s) pour {} au total.", a_facturer.len(), euros(total))}</p>
                        {move || articles.get().map(|r| {
                            let a = match r {
                                Ok(a) => a,
                                Err(e) => return view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| articles.refetch())/> }.into_any(),
                            };
                            let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string())).chain(a
                                .into_iter()
                                .filter(|x: &ArticleDto| x.actif && matches!(x.categorie.as_str(), "activite" | "frais"))
                                .map(|x| (x.id.to_string(), format!("{} · {}", x.code, x.libelle))))
                                .collect();
                            view! {
                                <Selection id="pf-article" libelle="Article de facturation" valeur=article options=choix/>
                            }.into_any()
                        })}
                        <Bouton
                            variante=Variante::Primaire
                            taille=Taille::Normale
                            en_cours=ecriture.en_cours
                            libelle_accessible="Mettre en facturation les lignes en attente".to_string()
                            on_click=Callback::new(move |_| {
                                let Ok(id) = article.get_untracked().parse::<Uuid>() else {
                                    ecriture.erreur.set(Some("Choisissez l'article de facturation.".into()));
                                    return;
                                };
                                ecriture.lancer(async move {
                                    let r = session::client().periscolaire_facturer(id).await?;
                                    Ok(phrase_resultat(&r))
                                });
                            })
                        >
                            "Mettre en facturation"
                        </Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Attestation de présence : PDF servi par le serveur après contrôle des droits (jamais d'URL sans session).
#[component]
fn Attestation() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(debut_annee_scolaire(aujourdhui()).to_string());
    let au = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    view! {
        <section class="per-section" aria-labelledby="pf-attestation">
            <h2 id="pf-attestation" class="vs-section-titre">"Attestation de présence"</h2>
            <RechercheEleve
                id="pf-recherche"
                libelle="Rechercher un élève"
                action="Attestation pour"
                on_choisir=Callback::new(move |c| eleve.set(Some(c)))
            />
            <ChampTexte id="pf-du" libelle="Du" valeur=du genre="date" requis=true/>
            <ChampTexte id="pf-au" libelle="Au" valeur=au genre="date" requis=true/>
            {move || eleve.get().map(|(id, nom)| view! {
                <p>
                    <a
                        href=format!("/web/api/periscolaire/eleves/{id}/attestation.pdf?du={}&au={}", du.get(), au.get())
                        download=format!("attestation-periscolaire-{id}.pdf")
                        aria-label=format!("Télécharger l'attestation de présence de {nom} en PDF")
                    >
                        {format!("Télécharger l'attestation de {nom} (PDF)")}
                    </a>
                </p>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::periscolaire::RefusFacturationDto;

    #[test]
    fn le_compte_rendu_dit_les_refus_et_la_reprise() {
        let r = ResultatFacturationDto {
            facturees: 3,
            deja_presentes: 1,
            refusees: vec![RefusFacturationDto {
                ligne_id: Uuid::nil(),
                code: "payeur_manquant".into(),
            }],
        };
        let p = phrase_resultat(&r);
        assert!(p.contains("3 ligne(s) mise(s) en facturation, 1 déjà présente(s)"));
        assert!(p.contains("aucun payeur désigné"));
        assert!(p.contains("rien n'est facturé deux fois"));
    }

    #[test]
    fn seules_les_lignes_pas_encore_facturees_sont_a_facturer() {
        let ligne = |consommee| LigneAFacturerDto {
            id: Uuid::from_u128(u128::from(consommee)),
            inscription_id: Uuid::nil(),
            activite_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            montant_centimes: 1_000,
            consommee,
        };
        let v = en_attente(vec![ligne(true), ligne(false)]);
        assert_eq!(v.len(), 1);
        assert!(!v[0].consommee);
    }

    #[test]
    fn l_attestation_part_du_debut_de_l_annee_scolaire() {
        let j = |a, m, d| NaiveDate::from_ymd_opt(a, m, d).unwrap();
        assert_eq!(debut_annee_scolaire(j(2027, 1, 15)), j(2026, 9, 1));
        assert_eq!(debut_annee_scolaire(j(2026, 9, 1)), j(2026, 9, 1));
        assert_eq!(debut_annee_scolaire(j(2027, 8, 31)), j(2026, 9, 1));
    }

    #[test]
    fn les_montants_gardent_deux_decimales() {
        assert_eq!(euros(12_005), "120,05 €");
        assert_eq!(euros(300), "3,00 €");
    }
}
