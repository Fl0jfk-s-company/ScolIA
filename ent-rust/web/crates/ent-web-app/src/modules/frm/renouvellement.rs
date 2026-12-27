//! Renouvellement de rentrée des accords (socle 18, lot FO8) : « reprendre mes choix de l'an dernier » pour la famille,
//! campagne, suivi et revue du catalogue pour le secrétariat et la direction.
//!
//! L'écran n'ajoute aucune règle : qualité du décideur, usages repris (accordés et expirés seulement), version relue et
//! droits `autorisations.gerer` sont décidés par le serveur. Les nouveaux usages ne sont jamais repris automatiquement.

use ent_types::accords_renouvellement::{
    AccordRenouvellement, CampagneRenouvellement, ReprendreBody, RevueObjetDto, SuiviCampagneDto,
    SujetRenouvellement,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, Confirmation, EnTetePage, EtatVide, Niveau, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

/// Libellé d'un statut d'usage du plan de renouvellement.
pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "a_reprendre" => "Accordé l'an dernier",
        "nouveau" => "Nouveau : à décider",
        "refuse" => "Refus maintenu",
        "valide" => "Encore valable",
        _ => "À vérifier",
    }
}

/// Teinte d'un statut d'usage.
pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "a_reprendre" => TonEtat::Avertissement,
        "nouveau" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

/// Usages que la reprise en un geste renouvelle : ceux accordés l'an dernier, jamais un usage nouveau ni un refus.
pub fn usages_a_reprendre(a: &AccordRenouvellement) -> Vec<String> {
    a.usages
        .iter()
        .filter(|u| u.statut == "a_reprendre")
        .map(|u| u.code.clone())
        .collect()
}

/// Libellé d'une raison de revue du catalogue.
pub fn libelle_raison(raison: &str) -> &'static str {
    match raison {
        "sans_version_publiee" => "Aucune version publiée",
        "texte_provisoire" => "Texte provisoire, à relire",
        "texte_ancien" => "Texte ancien",
        "brouillon_en_attente" => "Brouillon en attente de publication",
        _ => "À revoir",
    }
}

/// Part des choix déjà renouvelés, en pourcentage entier (0 s'il n'y a rien à suivre).
pub fn avancement(renouveles: i64, a_reprendre: i64) -> i64 {
    let total = renouveles + a_reprendre;
    if total <= 0 {
        0
    } else {
        (renouveles * 100 + total / 2) / total
    }
}

#[component]
pub fn PageRenouvellement() -> impl IntoView {
    let plan = LocalResource::new(|| async { session::client().accords_renouvellement().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| plan.refetch()));
    view! {
        <Title text="Reprendre mes choix de l'an dernier"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=navigation::FORMULAIRES_FRM>"Formulaires"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Renouvellement de rentrée"</span>
        </nav>
        <EnTetePage
            surtitre="Autorisations".to_string()
            titre="Reprendre mes choix de l'an dernier".to_string()
            sous_titre="Relisez le texte, puis reprenez en un geste ce que vous aviez accordé. Les nouveaux points restent à décider.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match plan.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos choix…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/>
            }
            .into_any(),
            Some(Ok(p)) => {
                let message = p.campagne.and_then(|c| c.message);
                let vide = p.sujets.is_empty();
                view! {
                    {message.map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
                    {if vide {
                        view! {
                            <EtatVide titre="Rien à renouveler" message="Aucun de vos accords n'est arrivé à échéance."/>
                        }.into_any()
                    } else {
                        p.sujets.into_iter().map(|s| view! { <SujetCarte s=s ecriture=ecriture/> }).collect_view().into_any()
                    }}
                }
                .into_any()
            }
        }}
    }
}

#[component]
fn SujetCarte(s: SujetRenouvellement, ecriture: Ecriture) -> impl IntoView {
    let titre = if s.eleve_id.is_some() {
        format!("Pour {}", s.prenom)
    } else {
        "Pour moi-même".to_string()
    };
    let eleve = s.eleve_id;
    view! {
        <section class="ra-section">
            <h2 class="vs-section-titre">{titre}</h2>
            {s.accords.into_iter().map(|a| view! { <CarteAccord a=a eleve=eleve ecriture=ecriture/> }).collect_view()}
        </section>
    }
}

#[component]
fn CarteAccord(
    a: AccordRenouvellement,
    eleve: Option<uuid::Uuid>,
    ecriture: Ecriture,
) -> impl IntoView {
    let lu = RwSignal::new(false);
    let usages = usages_a_reprendre(&a);
    let corps = ReprendreBody {
        objet_code: a.objet_code.clone(),
        eleve_id: eleve,
        version_vue: a.version_courante,
        usages,
    };
    let case_id = format!(
        "renouv-lu-{}-{}",
        a.objet_code,
        eleve.map(|e| e.to_string()).unwrap_or_default()
    );
    let precedent = a.texte_precedent.clone();
    let version_prec = a.version_precedente;
    view! {
        <article class="jvs-carte">
            <h3>{a.libelle.clone()}</h3>
            <ul class="jvs-liste">
                {a.usages.iter().map(|u| view! {
                    <li class="jvs-ligne">
                        <span>{u.libelle.clone()}</span>
                        <Badge libelle=libelle_statut(&u.statut) ton=ton_statut(&u.statut)/>
                    </li>
                }).collect_view()}
            </ul>
            {a.texte_provisoire.then(|| view! {
                <Alerte niveau=Niveau::Avertissement
                    titre="Ce texte est provisoire : l'établissement doit encore le confirmer.".to_string()/>
            })}
            <details>
                <summary>{format!("Texte en vigueur (version {})", a.version_courante)}</summary>
                <p>{a.texte.clone()}</p>
            </details>
            {precedent.map(|t| view! {
                <details>
                    <summary>{format!("Texte de l'an dernier (version {})", version_prec.unwrap_or(0))}</summary>
                    <p>{t}</p>
                </details>
            })}
            <p class="texte-attenue">
                "Les points marqués « Nouveau » ne sont jamais repris automatiquement : décidez-les à part."
            </p>
            <Case id=case_id libelle="J'ai lu le texte en vigueur et je reprends mes choix de l'an dernier.".to_string() coche=lu/>
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                desactive=Signal::derive(move || !lu.get())
                on_click=Callback::new(move |_| {
                    let c = corps.clone();
                    ecriture.lancer(async move {
                        session::client().accords_reprendre(&c).await?;
                        Ok("Vos choix de l'an dernier sont repris.".to_string())
                    });
                })
            >"Reprendre mes choix de l'an dernier"</Bouton>
        </article>
    }
}

// ---------------------------------------------------------------------------
// Campagne, suivi et revue du catalogue (secrétariat, direction)
// ---------------------------------------------------------------------------

#[component]
pub fn PageCampagne() -> impl IntoView {
    let suivi = LocalResource::new(|| async { session::client().accords_campagne().await });
    let revue = LocalResource::new(|| async { session::client().accords_revue().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        suivi.refetch();
        revue.refetch();
    }));
    view! {
        <Title text="Campagne de renouvellement de rentrée"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=navigation::FORMULAIRES_FRM>"Formulaires"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Campagne de rentrée"</span>
        </nav>
        <EnTetePage
            surtitre="Autorisations".to_string()
            titre="Campagne de renouvellement de rentrée".to_string()
            sous_titre="Vérifiez les textes, ouvrez la campagne en août, suivez ce qui reste à renouveler. Aucun nom de famille n'apparaît ici.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section class="ra-section" aria-labelledby="camp-revue">
            <h2 id="camp-revue" class="vs-section-titre">"1. Revue du catalogue"</h2>
            {move || match revue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| revue.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun accord actif" message="Activez d'abord les accords dont l'établissement a besoin."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|o| view! { <LigneRevue o=o/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="camp-suivi">
            <h2 id="camp-suivi" class="vs-section-titre">"2. Campagne et suivi"</h2>
            {move || match suivi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! { <OuvrirCampagne ecriture=ecriture/> }.into_any(),
                Some(Ok(Some(s))) => view! { <SuiviCarte s=s ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRevue(o: RevueObjetDto) -> impl IntoView {
    let version = o
        .version
        .map(|v| format!("version {v}"))
        .unwrap_or_else(|| "aucune version".to_string());
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{o.libelle.clone()}</strong>
                <span class="texte-attenue">{format!(" · {version} · {} usage(s)", o.nb_usages)}</span>
            </div>
            <div>
                {if o.raisons.is_empty() {
                    view! { <Badge libelle="Prêt pour la rentrée" ton=TonEtat::Ok/> }.into_any()
                } else {
                    o.raisons.iter().map(|r| view! {
                        <Badge libelle=libelle_raison(r) ton=TonEtat::Avertissement/>
                    }).collect_view().into_any()
                }}
            </div>
        </li>
    }
}

#[component]
fn OuvrirCampagne(ecriture: Ecriture) -> impl IntoView {
    let message = RwSignal::new(String::new());
    view! {
        <p>"Aucune campagne n'est ouverte. Le message ci-dessous s'affiche en tête de l'écran des familles."</p>
        <ZoneTexte id="camp-message" libelle="Message d'accueil (facultatif, 500 caractères au plus)" valeur=message/>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let m = message.get_untracked();
            let m = (!m.trim().is_empty()).then_some(m);
            ecriture.lancer(async move {
                session::client().accords_ouvrir_campagne(m).await?;
                Ok("La campagne de rentrée est ouverte.".to_string())
            });
        })>"Ouvrir la campagne de rentrée"</Bouton>
    }
}

fn en_tete_campagne(c: &CampagneRenouvellement) -> String {
    let fin = c.annee_scolaire + 1;
    if c.cloturee_le.is_some() {
        format!("Campagne {}-{fin} : close", c.annee_scolaire)
    } else {
        format!("Campagne {}-{fin} : ouverte", c.annee_scolaire)
    }
}

#[component]
fn SuiviCarte(s: SuiviCampagneDto, ecriture: Ecriture) -> impl IntoView {
    let ouverte = s.campagne.cloturee_le.is_none();
    let pct = avancement(s.total_renouveles, s.total_a_reprendre);
    view! {
        <h3>{en_tete_campagne(&s.campagne)}</h3>
        {s.campagne.message.clone().map(|m| view! { <p class="texte-attenue">{m}</p> })}
        <p>
            {format!(
                "{} choix renouvelés, {} restent à renouveler ({pct} % faits).",
                s.total_renouveles, s.total_a_reprendre
            )}
        </p>
        <ul class="jvs-liste">
            {s.objets.into_iter().map(|o| view! {
                <li class="jvs-ligne">
                    <strong>{o.libelle}</strong>
                    <span class="texte-attenue">
                        {format!(
                            "{} renouvelés · {} à renouveler ({} %)",
                            o.renouveles, o.a_reprendre, avancement(o.renouveles, o.a_reprendre)
                        )}
                    </span>
                </li>
            }).collect_view()}
        </ul>
        {ouverte.then(|| view! { <Relance a_relancer=s.a_relancer derniere=s.derniere_relance ecriture=ecriture/> })}
        {ouverte.then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().accords_cloturer_campagne().await?;
                    Ok("La campagne est close.".to_string())
                });
            })>"Clore la campagne"</Bouton>
        })}
    }
}

/// Relance des familles qui n'ont pas encore renouvelé : confirmation avant l'envoi, un envoi par jour au plus.
#[component]
fn Relance(
    a_relancer: i64,
    derniere: Option<chrono::NaiveDate>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let n = session::client().accords_relancer_campagne().await?;
            Ok(format!("Relance envoyée à {n} compte(s)."))
        });
    });
    view! {
        {derniere.map(|d| view! { <p class="texte-attenue">{format!("Dernière relance : {}.", d.format("%d/%m/%Y"))}</p> })}
        {(a_relancer > 0).then(|| view! {
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ouvert.set(true))>"Relancer les familles"</Bouton>
            <Confirmation ouvert=ouvert id="camp-relance" titre="Envoyer la relance ?"
                message=format!("{a_relancer} compte(s) recevront un message dans ScolIA, puis par e-mail ou notification selon leurs réglages. Le message ne cite aucun nom ni autorisation.")
                libelle_confirmer="Envoyer" libelle_annuler="Retour" on_confirmer=envoyer/>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::accords_renouvellement::UsageRenouvellement;

    fn usage(code: &str, statut: &str) -> UsageRenouvellement {
        UsageRenouvellement {
            code: code.into(),
            libelle: code.into(),
            statut: statut.into(),
            ma_decision: None,
            decide_le: None,
        }
    }

    #[test]
    fn la_reprise_ne_touche_ni_les_nouveaux_usages_ni_les_refus() {
        let a = AccordRenouvellement {
            objet_code: "droit_image".into(),
            libelle: "Droit à l'image".into(),
            nature: "consentement".into(),
            version_courante: 2,
            version_precedente: Some(1),
            texte_precedent: None,
            texte: "t".into(),
            texte_provisoire: false,
            usages: vec![
                usage("fil_classe", "a_reprendre"),
                usage("reseaux", "nouveau"),
                usage("site", "refuse"),
                usage("journal", "valide"),
            ],
        };
        assert_eq!(usages_a_reprendre(&a), vec!["fil_classe".to_string()]);
    }

    #[test]
    fn libelles_et_avancement() {
        assert_eq!(libelle_statut("nouveau"), "Nouveau : à décider");
        assert_eq!(
            libelle_raison("texte_provisoire"),
            "Texte provisoire, à relire"
        );
        assert_eq!(libelle_raison("inconnu"), "À revoir");
        assert_eq!(avancement(0, 0), 0);
        assert_eq!(avancement(1, 3), 25);
        assert_eq!(avancement(3, 0), 100);
    }
}
