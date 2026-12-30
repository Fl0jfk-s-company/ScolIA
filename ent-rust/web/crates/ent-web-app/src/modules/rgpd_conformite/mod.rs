//! **Protection des données de l'établissement** (socle 27, G1, G2 et G9).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Vue d'ensemble : ce qui reste à faire, mentions, documents, accès aux autres écrans | `/web/rgpd` | tout droit de la rubrique |
//! | Registre des traitements | `/web/rgpd/registre` | `conformite.lire` ; compléter `conformite.gerer` ; valider `conformite.valider` |
//! | Durées de conservation | `/web/rgpd/durees` | idem ; ajuster `conservation.regles.proposer` ; valider `conservation.regles.valider` |
//! | Analyse d'impact | `/web/rgpd/analyse-impact` | idem registre |
//! | Revue et rapport annuels | `/web/rgpd/revue-annuelle` | lire `conformite.lire` ; enregistrer `conformite.valider` |
//! | Fin de conservation, « ne pas supprimer », réquisitions, archives, fin de contrat | `/web/rgpd/…` | voir `rgpd_conservation` |
//!
//! Règle d'écran : tout arrive prérempli, l'établissement garde ou modifie. Rien n'est jamais dit « conforme » (R-RG9).

mod durees;
mod impact;
pub mod modele;
mod registre;
mod revue;

pub use durees::PageDureesConservation;
pub use impact::PageAnalyseImpact;
pub use registre::PageRegistreTraitements;
pub use revue::PageRevueAnnuelle;

use ent_web_api::conservation_types::ConformiteEtablissementDto;
use ent_web_api::rgpd_conformite_types::{
    DocumentBody, DocumentConformiteDto, MentionDto, PointOuvertDto, TableauConformiteDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;
use modele::{ecran_du_point, etat_document, libelle_public, non_vide, options, ETATS_DOCUMENT};

/// Les écrans de la rubrique, selon les droits : une seule entrée de menu mène à tous.
fn ecrans(m: &DroitsMoteur) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v = Vec::new();
    if m.a_etablissement("conformite.lire") {
        v.push((
            "/web/rgpd/registre",
            "Registre des traitements",
            "Ce que l'établissement fait des données, et pourquoi.",
        ));
        v.push((
            "/web/rgpd/durees",
            "Durées de conservation",
            "Combien de temps chaque donnée est gardée.",
        ));
        v.push((
            "/web/rgpd/analyse-impact",
            "Analyse d'impact",
            "Les risques pour les personnes et les mesures prises.",
        ));
        v.push((
            "/web/rgpd/revue-annuelle",
            "Revue et rapport annuels",
            "Le point de l'année et le rapport à présenter au conseil.",
        ));
    }
    let lire = m.a_etablissement("conformite.lire");
    if lire {
        v.push((
            "/web/rgpd/conservation",
            "Fin de conservation",
            "Ce qui arrive au bout de sa durée, à relire avant suppression.",
        ));
    }
    if lire || m.a_etablissement("conservation.geler") {
        v.push((
            "/web/rgpd/gels",
            "Ne pas supprimer",
            "Les dossiers gardés pour une raison précise.",
        ));
    }
    if m.a_etablissement("conservation.requisition.gerer") {
        v.push((
            "/web/rgpd/requisitions",
            "Réquisitions",
            "Quand une autorité demande un dossier.",
        ));
    }
    if lire {
        v.push((
            "/web/rgpd/archives",
            "Archives",
            "Préparer les versements au service d'archives.",
        ));
    }
    if m.a_etablissement("conservation.fin_contrat.preparer")
        || m.a_etablissement("conservation.fin_contrat.approuver")
    {
        v.push((
            "/web/rgpd/fin-contrat",
            "Fin de contrat",
            "Récupérer vos données avant de partir.",
        ));
    }
    if m.peut_recevoir_demandes_droits() {
        v.push((
            "/web/rgpd/demandes",
            "Demandes de droits",
            "Accès, rectification, effacement : les demandes des familles et du personnel.",
        ));
    }
    if m.peut_gerer_violations() {
        v.push((
            "/web/rgpd/violations",
            "Registre des violations",
            "Les incidents de données et l'échéance des 72 heures.",
        ));
    }
    if m.peut_consulter_traces_acces() {
        v.push((
            "/web/rgpd/acces",
            "Accès aux dossiers",
            "Qui a consulté quel dossier.",
        ));
    }
    if m.a_etablissement("conformite.lire") {
        v.push((
            "/web/conservation/sorties",
            "Élèves partis",
            "La fermeture des comptes après le départ d'un élève.",
        ));
    }
    v
}

#[component]
pub fn PageConformite() -> impl IntoView {
    let moteur = use_droits_moteur();
    let lire = Memo::new(move |_| moteur.with(|m| m.a_etablissement("conformite.lire")));
    view! {
        <Title text="Protection des données"/>
        <EnTetePage
            titre="Protection des données".to_string()
            sous_titre="Tout est prérempli par ScolIA. Gardez ce qui vous convient, modifiez le reste.".to_string()
        />
        <section class="classe-section" aria-labelledby="rgpd-ecrans">
            <h2 id="rgpd-ecrans">"Rubriques"</h2>
            <ul class="ui-liste">
                {move || moteur.with(ecrans).into_iter().map(|(href, titre, detail)| view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <a class="ui-liste__titre" href=href>{titre}</a>
                            <span class="ui-liste__detail">{detail}</span>
                        </div>
                    </li>
                }).collect_view()}
            </ul>
        </section>
        <Show when=move || lire.get()>
            <SectionEtablissements/>
            <SectionTableau/>
            <SectionMentions/>
        </Show>
    }
}

/// Qui suit plusieurs établissements voit les nombres de chacun. Une seule ligne : rien à comparer.
#[component]
fn SectionEtablissements() -> impl IntoView {
    let lignes = LocalResource::new(|| async { session::client().rgpd_mes_etablissements().await });
    view! {
        {move || match lignes.get() {
            None => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.len() < 2 => ().into_any(),
            Some(Ok(l)) => view! {
                <section class="classe-section" aria-labelledby="rgpd-etablissements">
                    <h2 id="rgpd-etablissements">"Mes établissements"</h2>
                    <ul class="ui-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{e.nom.clone()}</span>
                                    <span class="ui-liste__detail">{nombres_etablissement(&e)}</span>
                                </div>
                                {e.courant.then(|| view! {
                                    <Badge libelle="Établissement affiché" ton=TonEtat::Info/>
                                })}
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

fn nombres_etablissement(e: &ConformiteEtablissementDto) -> String {
    format!(
        "Points nécessaires : {}. Demandes ouvertes : {}, dont {} en retard. Violations ouvertes : {}. Durées à valider : {}.",
        e.points_bloquants,
        e.demandes_ouvertes,
        e.demandes_en_retard,
        e.violations_ouvertes,
        e.durees_non_validees
    )
}

#[component]
fn SectionTableau() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().conformite().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de ce qui reste à faire…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/>
            }.into_any(),
            Some(Ok(t)) => view! { <Tableau t=t ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau(t: TableauConformiteDto, ecriture: Ecriture) -> impl IntoView {
    let niveau = if t.etat.pret {
        Niveau::Succes
    } else {
        Niveau::Avertissement
    };
    let gerer = use_droits_moteur().with_untracked(|m| m.a_etablissement("conformite.gerer"));
    view! {
        <section class="classe-section" aria-labelledby="rgpd-reste">
            <h2 id="rgpd-reste">"Ce qui reste à faire"</h2>
            <Alerte niveau=niveau titre=t.etat.texte/>
            <ul class="ui-liste">{t.etat.points.into_iter().map(ligne_point).collect_view()}</ul>
        </section>
        <section class="classe-section" aria-labelledby="rgpd-documents">
            <h2 id="rgpd-documents">"Documents"</h2>
            <p class="texte-attenue">
                "Le registre, les durées, les mentions et l'analyse d'impact passent à « Fait » dès que vous les validez."
            </p>
            {t.documents.into_iter().map(|d| view! {
                <LigneDocument d=d ecriture=ecriture gerer=gerer/>
            }).collect_view()}
        </section>
    }
}

fn ligne_point(p: PointOuvertDto) -> impl IntoView {
    let (libelle, ton) = if p.gravite == "bloquant" {
        ("Nécessaire", TonEtat::Mal)
    } else {
        ("Conseillé", TonEtat::Avertissement)
    };
    let suite = match ecran_du_point(&p.code) {
        Some(href) => view! { <a href=href>"Ouvrir"</a> }.into_any(),
        None => view! { <span class="texte-attenue">"À la charge de ScolIA"</span> }.into_any(),
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{p.libelle}</span>
                <span class="ui-liste__detail">{suite}</span>
            </div>
            <Badge libelle=libelle ton=ton/>
        </li>
    }
}

#[component]
fn LigneDocument(d: DocumentConformiteDto, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let initial = etat_document(&d.etat);
    let etat = RwSignal::new(initial.to_string());
    let raison = RwSignal::new(String::new());
    let code = StoredValue::new(d.code.clone());
    let enregistrer = Callback::new(move |_| {
        let b = DocumentBody {
            etat: etat.get_untracked(),
            raison: non_vide(&raison.get_untracked())
                .filter(|_| etat.get_untracked() == "sans_objet"),
        };
        if b.etat == "sans_objet" && b.raison.is_none() {
            ecriture
                .erreur
                .set(Some("Dites pourquoi ce document est sans objet.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .conformite_document(&code.get_value(), &b)
                .await
                .map(|_| "Document mis à jour.".to_string())
        });
    });
    let id_raison = format!("rgpd-doc-raison-{}", d.code);
    view! {
        <div class="rgpd-ligne">
            <Selection id=format!("rgpd-doc-{}", d.code) libelle=d.libelle valeur=etat
                options=options(ETATS_DOCUMENT) desactive=Signal::stored(!gerer)/>
            {move || (gerer && etat.get() == "sans_objet" && initial != "sans_objet").then(|| view! {
                <ChampTexte id=id_raison.clone() libelle="Pourquoi" valeur=raison requis=true/>
            })}
            {move || (gerer && etat.get() != initial).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>
                    "Enregistrer"
                </Bouton>
            })}
        </div>
    }
}

// ───────────────────────────── Mentions d'information ─────────────────────────────

#[component]
fn SectionMentions() -> impl IntoView {
    let mentions = LocalResource::new(|| async { session::client().mentions_information().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mentions.refetch()));
    let moteur = use_droits_moteur();
    view! {
        <section class="classe-section" aria-labelledby="rgpd-mentions">
            <h2 id="rgpd-mentions">"Mentions d'information"</h2>
            <p>
                "ScolIA rédige le texte de chaque public à partir du registre et des durées. Publiez-le une fois le \
                 registre validé ; s'il change ensuite, il est signalé ici."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match mentions.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des mentions…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mentions.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let publier = moteur.with(|m| m.a_etablissement("conformite.valider"));
                    l.into_iter().map(|m| view! {
                        <Mention m=m ecriture=ecriture publier=publier/>
                    }).collect_view().into_any()
                }
            }}
        </section>
    }
}

/// État d'une mention : publiée et à jour, à republier, ou jamais publiée.
fn etat_mention(m: &MentionDto) -> (&'static str, TonEtat) {
    match (m.version_publiee, m.a_jour) {
        (Some(_), true) => ("Publiée", TonEtat::Ok),
        (Some(_), false) => ("À republier", TonEtat::Avertissement),
        (None, _) => ("Non publiée", TonEtat::Neutre),
    }
}

#[component]
fn Mention(m: MentionDto, ecriture: Ecriture, publier: bool) -> impl IntoView {
    let (libelle, ton) = etat_mention(&m);
    let public = StoredValue::new(m.public.clone());
    let nom = libelle_public(&m.public);
    let a_publier = publier && !m.a_jour;
    view! {
        <details class="rgpd-carte">
            <summary>{nom}" "<Badge libelle=libelle ton=ton/></summary>
            {m.publiee_le.map(|d| view! {
                <p class="texte-attenue">{format!("Dernière publication le {}.", date_heure_paris(d))}</p>
            })}
            {m.sections.into_iter().map(|s| view! {
                <h3>{s.titre}</h3>
                <ul>{s.lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
            }).collect_view()}
            {a_publier.then(|| view! {
                <div class="rgpd-carte__actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        libelle_accessible=format!("Publier la mention : {nom}")
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client()
                                .mentions_publier(&public.get_value())
                                .await
                                .map(|_| "Mention publiée.".to_string())
                        }))>
                        "Publier"
                    </Bouton>
                </div>
            })}
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chacun_ne_voit_que_ses_rubriques() {
        assert!(ecrans(&DroitsMoteur::default()).is_empty());
        let m = DroitsMoteur::new(vec![ent_web_api::DroitEffectif {
            action: "droits.recevoir".into(),
            portee: "etablissement".into(),
            cibles: Vec::new(),
        }]);
        let v: Vec<_> = ecrans(&m).into_iter().map(|e| e.0).collect();
        assert_eq!(v, ["/web/rgpd/demandes"]);
        let m = DroitsMoteur::new(vec![ent_web_api::DroitEffectif {
            action: "conservation.fin_contrat.approuver".into(),
            portee: "etablissement".into(),
            cibles: Vec::new(),
        }]);
        let v: Vec<_> = ecrans(&m).into_iter().map(|e| e.0).collect();
        assert_eq!(v, ["/web/rgpd/fin-contrat"]);
    }

    #[test]
    fn une_mention_depassee_se_republie() {
        let mut m = MentionDto {
            version_publiee: Some(1),
            ..Default::default()
        };
        assert_eq!(etat_mention(&m).0, "À republier");
        m.a_jour = true;
        assert_eq!(etat_mention(&m).0, "Publiée");
    }
}
