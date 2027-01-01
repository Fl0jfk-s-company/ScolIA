//! « Certificats de parcours » : `/web/documents/parcours`. Ce qui attend ma signature (ou la validation de la
//! direction), puis mes parcours : inscrire des élèves, écrire les lignes, envoyer à la signature. Le serveur
//! décide de tout ce que chacun voit et peut faire.

use ent_web_api::ApiError;
use ent_web_api::{BilanParcours, CertificatParcours, LigneSaisie, Parcours};
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "brouillon" => "En préparation",
        "a_signer" => "En attente des professeurs",
        "a_valider" => "En attente de la direction",
        "emis" => "Émis",
        _ => "Inconnu",
    }
}

fn message(b: &BilanParcours, fait: &str) -> String {
    if b.ignores > 0 {
        format!(
            "{} {fait}, {} laissé(s) de côté (pas dans le bon état).",
            b.faits, b.ignores
        )
    } else {
        format!("{} {fait}.", b.faits)
    }
}

#[component]
pub fn PageParcours() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Certificats de parcours"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Certificats de parcours".to_string()
            sous_titre="Les activités des élèves, signées par les professeurs puis la direction.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Tableau/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let parcours = LocalResource::new(move || {
        version.track();
        async { session::client().parcours_liste().await }
    });
    let a_traiter = LocalResource::new(move || {
        version.track();
        async { session::client().parcours_a_traiter().await }
    });
    let choisi = RwSignal::new(None::<Uuid>);
    let nom = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        let (n, d) = (nom.get_untracked(), description.get_untracked());
        ecriture.lancer(async move {
            session::client().parcours_creer(&n, &d).await?;
            Ok("Parcours créé.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match a_traiter.get() {
            Some(Ok(l)) if !l.is_empty() => view! { <ATraiter certificats=l ecriture=ecriture/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_traiter.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        <section aria-label="Parcours">
            <h2 class="vs-section-titre">"Parcours"</h2>
            {move || match parcours.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des parcours…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Vous n'avez pas de parcours à tenir."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parcours.refetch())/> }.into_any(),
                Some(Ok(l)) if l.parcours.is_empty() => view! { <EtatVide titre="Aucun parcours" message="Créez le premier ci-dessous : PIX, secourisme, médiation, atelier…"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.parcours.into_iter().map(|p| {
                            let id = p.id;
                            let resume = format!(
                                "{} : {} élève(s), {} certificat(s) émis{}",
                                p.nom, p.eleves, p.emis, if p.actif { "" } else { " (fermé)" }
                            );
                            view! {
                                <li><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>{resume}</Bouton></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || {
                let id = choisi.get()?;
                let l = parcours.get()?.ok()?;
                let p = l.parcours.into_iter().find(|p| p.id == id)?;
                Some(view! { <Detail parcours=p gestionnaire=l.gestionnaire ecriture=ecriture version=version/> })
            }}
        </section>
        <section class="pile" aria-label="Nouveau parcours" hidden=move || matches!(parcours.get(), Some(Err(ApiError::Interdit(_))))>
            <h2 class="vs-section-titre">"Nouveau parcours"</h2>
            <ChampTexte id="pa-nom" libelle="Nom du parcours" valeur=nom/>
            <ZoneTexte id="pa-description" libelle="Description (facultative)" valeur=description/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=creer>"Créer le parcours"</Bouton>
        </section>
    }
}

/// Ce qui attend la personne : à signer (professeur) ou à valider (direction).
#[component]
fn ATraiter(certificats: Vec<CertificatParcours>, ecriture: Ecriture) -> impl IntoView {
    let ids = |statut: &str| -> Vec<Uuid> {
        certificats
            .iter()
            .filter(|c| c.statut == statut)
            .map(|c| c.id)
            .collect()
    };
    let (a_signer, a_valider) = (ids("a_signer"), ids("a_valider"));
    let etape = move |etape: &'static str, fait: &'static str, lot: Vec<Uuid>| {
        ecriture.lancer(async move {
            let b = session::client().parcours_etape(etape, &lot).await?;
            Ok(message(&b, fait))
        });
    };
    let n_signer = a_signer.len();
    let n_valider = a_valider.len();
    let (a_signer, a_valider) = (StoredValue::new(a_signer), StoredValue::new(a_valider));
    view! {
        <section aria-label="À traiter">
            <h2 class="vs-section-titre">"À traiter"</h2>
            <div class="ui-barre-action">
                {(n_signer > 0).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| etape("signature", "signé(s)", a_signer.get_value()))>
                        {format!("Signer les {n_signer}")}
                    </Bouton>
                })}
                {(n_valider > 0).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| etape("validation", "certificat(s) émis", a_valider.get_value()))>
                        {format!("Valider et émettre les {n_valider}")}
                    </Bouton>
                })}
            </div>
            {certificats.into_iter().map(|c| view! { <Certificat certificat=c ecriture=ecriture/> }).collect_view()}
        </section>
    }
}

#[component]
fn Certificat(certificat: CertificatParcours, ecriture: Ecriture) -> impl IntoView {
    let c = certificat;
    let id = c.id;
    let titre = format!(
        "{} {} — {} — {}",
        c.eleve,
        c.classe.clone().unwrap_or_default(),
        c.parcours,
        libelle_statut(&c.statut)
    );
    let brouillon = c.statut == "brouillon";
    let en_cours = c.statut == "a_signer" || c.statut == "a_valider";
    let a_signer = c.statut == "a_signer" && c.signataires.iter().any(|s| s.moi && !s.a_signe);
    let motif = RwSignal::new(String::new());
    let signataires = c
        .signataires
        .iter()
        .map(|s| format!("{}{}", s.nom, if s.a_signe { " (signé)" } else { "" }))
        .collect::<Vec<_>>()
        .join(", ");
    let renvoyer = Callback::new(move |_| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().parcours_retour(id, &m).await?;
            Ok("Renvoyé en préparation.".to_string())
        });
    });
    view! {
        <article class="pile" aria-label=titre.clone()>
            <h3>{titre.clone()}</h3>
            {c.motif_retour.map(|m| view! { <p class="champ-erreur">{format!("Renvoyé : {m}")}</p> })}
            <ul>
                {c.lignes.into_iter().map(|l| {
                    let lid = l.id;
                    let texte = [l.titre, l.periode, l.description]
                        .into_iter()
                        .filter(|t| !t.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    view! {
                        <li>
                            {format!("{texte} (par {})", l.auteur)}
                            {(brouillon && l.de_moi).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().parcours_retirer_ligne(lid).await?;
                                    Ok("Ligne retirée.".to_string())
                                }))>"Retirer la ligne"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {(!signataires.is_empty()).then(|| view! { <p class="texte-attenue">{format!("Signataires : {signataires}")}</p> })}
            {a_signer.then(|| view! {
                <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let b = session::client().parcours_etape("signature", &[id]).await?;
                    Ok(message(&b, "signé(s)"))
                }))>"Signer"</Bouton>
            })}
            {en_cours.then(|| view! {
                <ChampTexte id=format!("pa-motif-{id}") libelle="Motif du renvoi" valeur=motif/>
                <Bouton variante=Variante::Secondaire on_click=renvoyer>"Renvoyer pour correction"</Bouton>
            })}
            {brouillon.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().parcours_desinscrire(id).await?;
                    Ok("Élève retiré du parcours.".to_string())
                }))>"Retirer cet élève"</Bouton>
            })}
        </article>
    }
}

#[component]
fn Detail(
    parcours: Parcours,
    gestionnaire: bool,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = parcours.id;
    let certificats = LocalResource::new(move || {
        version.track();
        async move { session::client().parcours_certificats(id).await }
    });
    let classe = RwSignal::new(String::new());
    let (titre, periode, detail) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let recherche = RwSignal::new(String::new());
    let collegue = RwSignal::new(String::new());
    let collegues = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().annuaire_personnel(&q, "actif").await
            }
        }
    });
    let brouillons = move || -> Vec<Uuid> {
        certificats
            .get_untracked()
            .and_then(Result::ok)
            .map(|l| {
                l.iter()
                    .filter(|c| c.statut == "brouillon")
                    .map(|c| c.id)
                    .collect()
            })
            .unwrap_or_default()
    };
    let inscrire = Callback::new(move |_| {
        let c = classe.get_untracked();
        ecriture.lancer(async move {
            let b = session::client()
                .parcours_inscrire(id, Some(&c), &[])
                .await?;
            Ok(message(&b, "élève(s) inscrit(s)"))
        });
    });
    let ajouter = Callback::new(move |_| {
        let l = LigneSaisie {
            titre: titre.get_untracked(),
            periode: periode.get_untracked(),
            description: detail.get_untracked(),
        };
        let ids = brouillons();
        ecriture.lancer(async move {
            let b = session::client().parcours_ligne(&ids, &l).await?;
            Ok(message(&b, "certificat(s) complété(s)"))
        });
    });
    let envoyer = Callback::new(move |_| {
        let ids = brouillons();
        ecriture.lancer(async move {
            let b = session::client().parcours_etape("soumission", &ids).await?;
            Ok(message(&b, "certificat(s) envoyé(s) à la signature"))
        });
    });
    let associer = Callback::new(move |_| {
        let Ok(u) = Uuid::parse_str(&collegue.get_untracked()) else {
            ecriture.manque("Choisissez un collègue.");
            return;
        };
        ecriture.lancer(async move {
            session::client().parcours_collaborateur(id, u).await?;
            Ok("Collègue ajouté à l'équipe.".to_string())
        });
    });
    let a_confirmer = RwSignal::new(false);
    let supprimer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().parcours_supprimer(id).await?;
            Ok("Parcours supprimé, ou fermé s'il a des certificats émis.".to_string())
        });
    });
    view! {
        <section class="pile" aria-label=parcours.nom.clone()>
            <h3>{parcours.nom.clone()}</h3>
            <p class="texte-attenue">{parcours.description.clone()}</p>
            <ChampTexte id="pa-classe" libelle="Inscrire une classe (ex. 3C)" valeur=classe/>
            <Bouton variante=Variante::Secondaire on_click=inscrire>"Inscrire la classe"</Bouton>
            <ChampTexte id="pa-l-titre" libelle="Ligne à ajouter à tous les certificats en préparation" valeur=titre/>
            <ChampTexte id="pa-l-periode" libelle="Période (facultative)" valeur=periode/>
            <ZoneTexte id="pa-l-detail" libelle="Précisions (facultatives)" valeur=detail/>
            <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter la ligne"</Bouton>
            <Bouton variante=Variante::Primaire on_click=envoyer>"Envoyer à la signature"</Bouton>
            <ChampTexte id="pa-collegue-q" libelle="Associer un collègue (deux lettres au moins)" valeur=recherche genre="search"/>
            {move || match collegues.get() {
                Some(Ok(l)) if !l.is_empty() => {
                    let options = std::iter::once((String::new(), "Choisir".to_string()))
                        .chain(l.into_iter().filter_map(|a| a.user_id.map(|u| (u.to_string(), a.nom_affiche))))
                        .collect::<Vec<_>>();
                    view! {
                        <Selection id="pa-collegue" libelle="Collègue" valeur=collegue options=options/>
                        <Bouton variante=Variante::Secondaire on_click=associer>"Ajouter à l'équipe"</Bouton>
                    }.into_any()
                }
                _ => ().into_any(),
            }}
            {move || match certificats.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des certificats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| certificats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Inscrivez une classe pour commencer."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <Certificat certificat=c ecriture=ecriture/> }).collect_view().into_any(),
            }}
            {gestionnaire.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_confirmer.set(true))>"Supprimer ce parcours"</Bouton>
                <Confirmation ouvert=a_confirmer id="pa-supprimer" titre="Supprimer ce parcours ?"
                    message="Les certificats en préparation sont effacés. S'il y a des certificats émis, le parcours est seulement fermé."
                    libelle_confirmer="Supprimer" danger=true on_confirmer=supprimer/>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_statut_a_un_libelle_clair() {
        for s in ["brouillon", "a_signer", "a_valider", "emis"] {
            assert_ne!(libelle_statut(s), "Inconnu");
        }
    }

    #[test]
    fn le_bilan_dit_ce_qui_reste() {
        let b = BilanParcours {
            faits: 2,
            ignores: 1,
        };
        assert!(message(&b, "signé(s)").contains("1 laissé"));
    }
}
