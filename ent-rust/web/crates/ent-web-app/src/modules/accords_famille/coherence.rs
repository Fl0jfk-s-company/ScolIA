//! Cohérence des accords (socle 18, lot FO5) : `/web/autorisations/coherence`, pour qui gère les autorisations
//! (`autorisations.gerer`). Incohérences à traiter, contrôle à la demande, saisie d'un usage pour une classe, usages en
//! cours et bilan par accord.
//!
//! L'écran n'ajoute aucune règle : droits, verdicts, élèves écartés et justifications permises sont décidés par le serveur.

use ent_types::accords_coherence::{
    CoherenceDto, CoherenceObjetDto, DeclarerUsagesBody, IncoherenceDto, ObjetChoixDto,
    TraiterIncoherenceBody, UsageDeclareDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui};

/// Libellé d'un verdict qui ne permet pas l'usage.
pub fn libelle_verdict(verdict: &str) -> &'static str {
    match verdict {
        "refuse" => "Refusé",
        "en_attente" => "Réponse attendue",
        "desaccord" => "Désaccord entre responsables",
        "expire" => "Accord expiré",
        "a_renouveler" => "À renouveler",
        "protege" => "Élève protégé",
        _ => "Accord introuvable",
    }
}

/// Types d'usage proposés à la saisie à la main.
pub fn types_usage() -> Vec<(String, String)> {
    [
        (
            "transmission_association",
            "Liste transmise à une association",
        ),
        ("publication_image", "Image publiée"),
        ("production_publiee", "Production d'élève publiée"),
        ("trombinoscope_famille", "Trombinoscope montré aux familles"),
        ("enregistrement_visio", "Enregistrement d'un cours"),
        ("sortie_participant", "Participation à une sortie"),
    ]
    .into_iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect()
}

#[component]
pub fn PageCoherenceAccords() -> impl IntoView {
    let tableau: LocalResource<Result<CoherenceDto, ApiError>> =
        LocalResource::new(|| async { session::client().accords_coherence().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <Title text="Cohérence des accords"/>
        <EnTetePage titre="Cohérence des accords".to_string()
            sous_titre="Ce qui est publié ou transmis doit rester couvert par un accord. Traitez ici les écarts.".to_string()>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let b = session::client().accords_coherence_controler().await?;
                        Ok(format!(
                            "{} usage(s) contrôlé(s) : {} écart(s) nouveau(x), {} régularisé(s).",
                            b.examines, b.nouvelles, b.regularisees
                        ))
                    });
                })>"Contrôler maintenant"</Bouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la cohérence…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé à qui gère les autorisations."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Tableau t=t ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau(t: CoherenceDto, ecriture: Ecriture) -> impl IntoView {
    let CoherenceDto {
        ouvertes,
        usages,
        total_usages,
        par_objet,
        objets,
    } = t;
    let affiches = usages.len() as i64;
    view! {
        <section class="ra-section" aria-labelledby="coh-ecarts">
            <h2 id="coh-ecarts" class="vs-section-titre">"Écarts à traiter"</h2>
            {if ouvertes.is_empty() {
                view! { <EtatVide titre="Aucun écart" message="Tous les usages déclarés sont couverts, ou déjà traités."/> }.into_any()
            } else {
                view! {
                    <ul class="jvs-liste">
                        {ouvertes.into_iter().map(|i| view! { <Ecart i=i ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <Declaration objets=objets ecriture=ecriture/>
        <section class="ra-section" aria-labelledby="coh-usages">
            <h2 id="coh-usages" class="vs-section-titre">"Usages en cours"</h2>
            {if usages.is_empty() {
                view! { <EtatVide titre="Aucun usage déclaré" message="Déclarez ci-dessus une liste transmise ou une publication."/> }.into_any()
            } else {
                view! {
                    <p class="texte-attenue">{format!("{affiches} affiché(s) sur {total_usages}, les plus récents d'abord.")}</p>
                    <ul class="jvs-liste">
                        {usages.into_iter().map(|u| view! { <LigneUsage u=u ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        {(!par_objet.is_empty()).then(|| view! {
            <section class="ra-section" aria-labelledby="coh-bilan">
                <h2 id="coh-bilan" class="vs-section-titre">"Bilan par accord"</h2>
                <ul class="jvs-liste">
                    {par_objet.into_iter().map(|o| view! { <li class="jvs-ligne">{ligne_bilan(&o)}</li> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

fn ligne_bilan(o: &CoherenceObjetDto) -> String {
    let delai = o
        .delai_moyen_heures
        .map(|h| format!(", traités en {h} h en moyenne"))
        .unwrap_or_default();
    format!(
        "{} : {} usage(s) en cours, {} écart(s) ouvert(s), {} traité(s){delai}.",
        o.libelle, o.usages_en_cours, o.ouvertes, o.traitees
    )
}

#[component]
fn Ecart(i: IncoherenceDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = i.id;
    let motif = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = TraiterIncoherenceBody { issue: "retirer".into(), motif: None };
            session::client().accords_traiter_incoherence(id, &b).await?;
            Ok("Usage retiré. Pensez à retirer aussi la publication ou à prévenir le destinataire.".to_string())
        });
    });
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{i.eleve.clone()}</strong>
                <span class="texte-attenue">{format!(" · {} · {} · {}", i.intitule, i.objet, i.usage)}</span>
                <p class="texte-attenue">{format!("Constaté le {}", a_paris(i.detecte_le).format("%d/%m/%Y"))}</p>
            </div>
            <Badge libelle=libelle_verdict(&i.verdict) ton=TonEtat::Avertissement/>
            <div class="ra-actions">
                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ouvert.set(true))>"Retirer l'usage"</Bouton>
                <Confirmation ouvert=ouvert id=format!("coh-retrait-{id}") titre="Retirer cet usage ?"
                    message="L'usage est clos dans ScolIA. La publication ou la liste déjà transmise se retire à part."
                    libelle_confirmer="Retirer" libelle_annuler="Retour" danger=true on_confirmer=retirer/>
                {i.justifiable.then(|| view! {
                    <ChampTexte id=format!("coh-motif-{id}") libelle="Motif pour conserver l'usage" valeur=motif/>
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            if m.trim().chars().count() < 5 {
                                ecriture.erreur.set(Some("Indiquez le motif (5 caractères au moins).".into()));
                                return;
                            }
                            ecriture.lancer(async move {
                                let b = TraiterIncoherenceBody { issue: "justifier".into(), motif: Some(m) };
                                session::client().accords_traiter_incoherence(id, &b).await?;
                                Ok("Justification enregistrée.".to_string())
                            });
                        })>"Justifier"</Bouton>
                })}
            </div>
        </li>
    }
}

#[component]
fn LigneUsage(u: UsageDeclareDto, ecriture: Ecriture) -> impl IntoView {
    let id = u.id;
    let ouvert = RwSignal::new(false);
    let fin =
        u.au.map(|a| format!(" jusqu'au {}", a.format("%d/%m/%Y")))
            .unwrap_or_default();
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().accords_retirer_usage(id).await?;
            Ok("Usage retiré.".to_string())
        });
    });
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{u.eleve.clone()}</strong>
                <span class="texte-attenue">{format!(" · {} · {} · {}", u.intitule, u.objet, u.usage)}</span>
                <p class="texte-attenue">{format!("Depuis le {}{fin}", u.du.format("%d/%m/%Y"))}</p>
            </div>
            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                libelle_accessible=format!("Retirer l'usage {} de {}", u.intitule, u.eleve)
                on_click=Callback::new(move |_| ouvert.set(true))>"Retirer"</Bouton>
            <Confirmation ouvert=ouvert id=format!("coh-usage-{id}") titre="Retirer cet usage ?"
                message="Il ne sera plus contrôlé ni montré à la famille."
                libelle_confirmer="Retirer" libelle_annuler="Retour" on_confirmer=retirer/>
        </li>
    }
}

#[component]
fn Declaration(objets: Vec<ObjetChoixDto>, ecriture: Ecriture) -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let objet = RwSignal::new(String::new());
    let usage = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let genre = RwSignal::new("transmission_association".to_string());
    let intitule = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let ecartes = RwSignal::new(Vec::<String>::new());
    let mut choix_objets = vec![(String::new(), "Choisissez un accord".to_string())];
    choix_objets.extend(objets.iter().map(|o| (o.code.clone(), o.libelle.clone())));
    view! {
        <section class="ra-section" aria-labelledby="coh-declarer">
            <h2 id="coh-declarer" class="vs-section-titre">"Déclarer un usage"</h2>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let (o, u, t) = (objet.get_untracked(), usage.get_untracked(), intitule.get_untracked());
                let Ok(classe_id) = classe.get_untracked().parse::<Uuid>() else {
                    ecriture.erreur.set(Some("Choisissez une classe.".into()));
                    return;
                };
                if o.is_empty() || u.is_empty() || t.trim().is_empty() {
                    ecriture.erreur.set(Some("Choisissez l'accord et l'usage, puis donnez un intitulé.".into()));
                    return;
                }
                let body = DeclarerUsagesBody {
                    objet_code: o,
                    usage_code: u,
                    contexte_type: genre.get_untracked(),
                    intitule: t,
                    classe_id,
                    au: au.get_untracked().parse().ok(),
                };
                ecriture.lancer(async move {
                    let b = session::client().accords_declarer_usages(&body).await?;
                    ecartes.set(
                        b.ecartes.iter()
                            .map(|e| format!("{} : {}", e.eleve, libelle_verdict(&e.verdict)))
                            .collect(),
                    );
                    Ok(format!("{} élève(s) enregistré(s), {} écarté(s).", b.declares, b.ecartes.len()))
                });
            }>
                <Selection id="coh-objet" libelle="Accord" valeur=objet options=choix_objets requis=true/>
                {move || {
                    let code = objet.get();
                    let mut options = vec![(String::new(), "Choisissez un usage".to_string())];
                    if let Some(o) = objets.iter().find(|o| o.code == code) {
                        options.extend(o.usages.iter().map(|u| (u.code.clone(), u.libelle.clone())));
                    }
                    view! { <Selection id="coh-usage" libelle="Usage" valeur=usage options=options requis=true/> }
                }}
                {move || classes.get().map(|r| match r {
                    Ok(l) => {
                        let mut options = vec![(String::new(), "Choisissez une classe".to_string())];
                        options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                        view! { <Selection id="coh-classe" libelle="Classe" valeur=classe options=options requis=true/> }.into_any()
                    }
                    Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                })}
                <Selection id="coh-genre" libelle="Type d'usage" valeur=genre options=types_usage()/>
                <ChampTexte id="coh-intitule" libelle="Intitulé (lu aussi par les familles)" valeur=intitule requis=true/>
                <ChampTexte id="coh-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Vérifier et déclarer"</Bouton>
            </form>
            {move || {
                let l = ecartes.get();
                (!l.is_empty()).then(|| view! {
                    <div role="alert">
                        <p><strong>"À retirer de votre liste : l'usage n'est pas permis pour ces élèves."</strong></p>
                        <ul>{l.into_iter().map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
                    </div>
                })
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_et_bilan_se_lisent_en_francais() {
        assert_eq!(libelle_verdict("refuse"), "Refusé");
        assert_eq!(libelle_verdict("inconnu"), "Accord introuvable");
        let o = CoherenceObjetDto {
            libelle: "Droit à l'image".into(),
            usages_en_cours: 3,
            ouvertes: 1,
            traitees: 2,
            delai_moyen_heures: Some(5),
        };
        assert_eq!(
            ligne_bilan(&o),
            "Droit à l'image : 3 usage(s) en cours, 1 écart(s) ouvert(s), 2 traité(s), traités en 5 h en moyenne."
        );
    }
}
