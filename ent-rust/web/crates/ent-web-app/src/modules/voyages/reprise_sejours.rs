//! `/web/voyages/reprise` (lot V0d) : reprendre les séjours de l'application actuelle. On envoie l'export, on traite les
//! écarts, on rapproche les élèves, on désigne le porteur, puis on bascule séjour par séjour. Aucune règle ici : droit,
//! contrôles de bascule et écarts viennent du serveur.

use chrono::NaiveDate;
use ent_web_api::{LigneBasculeDto, RapportSejoursDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::modules::import_siecle::octets_choisis;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les séjours du fichier : une liste, ou un objet qui la porte sous `sejours`.
pub fn sejours_du_fichier(octets: &[u8]) -> Result<serde_json::Value, String> {
    let v: serde_json::Value =
        serde_json::from_slice(octets.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(octets))
            .map_err(|_| "Ce fichier n'est pas un export de séjours.".to_string())?;
    let liste = match v {
        serde_json::Value::Array(_) => v,
        serde_json::Value::Object(mut o) => o
            .remove("sejours")
            .filter(serde_json::Value::is_array)
            .ok_or_else(|| "Ce fichier ne contient pas de liste de séjours.".to_string())?,
        _ => return Err("Ce fichier n'est pas un export de séjours.".into()),
    };
    if liste.as_array().is_some_and(Vec::is_empty) {
        return Err("La liste des séjours est vide.".into());
    }
    Ok(liste)
}

pub fn resume_rapport(r: &RapportSejoursDto) -> String {
    let mut t = format!(
        "{} séjour(s) créé(s), {} mis à jour, {} déjà à ScolIA. Élèves : {} rapproché(s), {} à rapprocher. {} écart(s).",
        r.crees, r.mis_a_jour, r.intacts_scolia, r.participants_rapproches, r.participants_a_rapprocher, r.ecarts
    );
    if r.refus_des_familles > 0 {
        t.push_str(&format!(
            " {} refus des familles (jamais inscrits).",
            r.refus_des_familles
        ));
    }
    if r.accords_a_attester > 0 {
        t.push_str(&format!(
            " {} accord(s) à attester après la bascule.",
            r.accords_a_attester
        ));
    }
    if !r.statuts_inconnus.is_empty() {
        t.push_str(&format!(
            " Statuts inconnus, séjours ignorés : {}.",
            r.statuts_inconnus.join(", ")
        ));
    }
    t
}

#[component]
pub fn PageRepriseSejours() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let tableau = LocalResource::new(move || {
        version.get();
        async { session::client().voyage_reprise_tableau().await }
    });
    let ouvert = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Reprise des séjours"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Reprendre les séjours de l'application actuelle".to_string()
            sous_titre="Envoyez l'export, réglez les écarts, puis basculez chaque séjour quand tout est vert.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Depot ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des séjours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun séjour repris" message="Envoyez un export pour commencer."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|s| view! { <li class="jvs-ligne"><Sejour ligne=s ouvert=ouvert ecriture=ecriture version=version/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Depot(ecriture: Ecriture) -> impl IntoView {
    let fichier = NodeRef::<leptos::html::Input>::new();
    let gel = RwSignal::new(String::new());
    let fin_vol = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(champ) = fichier.get_untracked() else {
            return;
        };
        let (g, f) = (
            gel.get_untracked().parse::<NaiveDate>(),
            fin_vol.get_untracked().parse::<NaiveDate>(),
        );
        ecriture.lancer(async move {
            let (Ok(g), Ok(f)) = (g, f) else {
                return Err(ent_web_api::ApiError::Decodage(
                    "Indiquez les deux dates.".into(),
                ));
            };
            let (_, octets) = octets_choisis(&champ)
                .await
                .map_err(ent_web_api::ApiError::Decodage)?
                .ok_or_else(|| ent_web_api::ApiError::Decodage("Choisissez un fichier.".into()))?;
            let sejours = sejours_du_fichier(&octets).map_err(ent_web_api::ApiError::Decodage)?;
            let r = session::client()
                .voyage_reprise_importer(g, f, sejours)
                .await?;
            Ok(resume_rapport(&r))
        });
    };
    view! {
        <section aria-labelledby="rsv-depot">
            <h2 id="rsv-depot">"Envoyer l'export"</h2>
            <form on:submit=envoyer novalidate=true>
                <ChampTexte id="rsv-gel" libelle="Date de gel de l'ancienne application" genre="date" valeur=gel/>
                <ChampTexte id="rsv-vol" libelle="Dernier départ traité comme « en vol »" genre="date" valeur=fin_vol/>
                <label for="rsv-fichier">"Export des séjours (JSON, 6 Mo au plus)"</label>
                <input id="rsv-fichier" type="file" accept=".json,application/json" node_ref=fichier/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Reprendre"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Sejour(
    ligne: LigneBasculeDto,
    ouvert: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = ligne.id;
    let deja = ligne.proprietaire == "scolia";
    let basculable = ligne.basculable;
    let detail = StoredValue::new(ligne.clone());
    view! {
        <h3>{ligne.titre.clone()}</h3>
        {if deja {
            view! { <Badge libelle="Dans ScolIA" ton=TonEtat::Ok/> }.into_any()
        } else if basculable {
            view! { <Badge libelle="Prêt à basculer" ton=TonEtat::Info/> }.into_any()
        } else {
            view! { <Badge libelle="À préparer" ton=TonEtat::Avertissement/> }.into_any()
        }}
        <p>{format!("Départ le {} · {} participant(s), {} à rapprocher · {} écart(s) · pièces {} sur {}",
            ligne.debut.format("%d/%m/%Y"), ligne.participants_total, ligne.participants_a_rapprocher,
            ligne.ecarts_non_traites, ligne.pieces_copiees, ligne.pieces_attendues)}</p>
        {ligne.sortie_id.map(|s| view! { <a href=format!("/web/voyages/{s}")>"Ouvrir la sortie"</a> })}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))>"Préparer"</Bouton>
        <Show when=move || ouvert.get() == Some(id)>
            <Preparation ligne=detail ecriture=ecriture version=version/>
        </Show>
    }
}

#[component]
fn Preparation(
    ligne: StoredValue<LigneBasculeDto>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let l = ligne.get_value();
    let id = l.id;
    let deja = l.proprietaire == "scolia";
    let ecarts = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_reprise_ecarts(id).await }
    });
    let a_rapprocher = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_reprise_a_rapprocher(id).await }
    });
    let pieces = RwSignal::new(l.pieces_copiees.to_string());
    let motif = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    view! {
        <h4>"Contrôles"</h4>
        <ul>
            {l.controles.iter().map(|c| view! { <li>{if c.ok { "✓ " } else { "✗ " }}{c.detail.clone()}</li> }).collect_view()}
        </ul>
        <h4>"Écarts"</h4>
        {move || match ecarts.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des écarts…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun écart."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>
                    {l.into_iter().map(|e| {
                        let eid = e.id;
                        view! {
                            <li>
                                {e.detail}
                                {match e.traite_le {
                                    Some(_) => view! { <Badge libelle="Traité" ton=TonEtat::Ok/> }.into_any(),
                                    None => view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move { session::client().voyage_reprise_ecart_traiter(eid).await.map(|()| "Écart marqué traité.".to_string()) });
                                        })>"Marquer traité"</Bouton>
                                    }.into_any(),
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {(!deja).then(|| view! {
            <h4>"Élèves à rapprocher"</h4>
            {move || match a_rapprocher.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des élèves…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_rapprocher.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Tous les participants sont rapprochés."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|p| {
                            let source = p.source_id.clone();
                            let nom = format!("{} {} ({})", p.prenom_source.unwrap_or_default(), p.nom_source.unwrap_or_default(), p.classe_source.unwrap_or_else(|| "classe inconnue".into()));
                            view! {
                                <li>
                                    {nom}
                                    <RechercheEleve id=format!("rsv-el-{source}") libelle="Élève de ScolIA" on_choisir=Callback::new(move |(eleve, _)| {
                                        let source = source.clone();
                                        ecriture.lancer(async move { session::client().voyage_reprise_rapprocher(id, &source, eleve).await.map(|()| "Élève rapproché.".to_string()) });
                                    })/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h4>"Porteur du projet"</h4>
            <RecherchePersonnel id=format!("rsv-porteur-{id}") libelle="Chercher le porteur" on_choisir=Callback::new(move |(user, nom): (Uuid, String)| {
                ecriture.lancer(async move {
                    let mut agents = session::client().annuaire_personnel(&nom, "actif").await?;
                    agents.extend(session::client().annuaire_personnel("", "actif").await?);
                    let agent = agents.into_iter().find(|a| a.user_id == Some(user)).ok_or_else(|| ent_web_api::ApiError::Decodage("Agent introuvable.".into()))?;
                    let fiche = session::client().fiche_agent(agent.agent_id).await?;
                    session::client().voyage_reprise_porteur(id, fiche.identite.personne_id).await.map(|()| "Porteur désigné.".to_string())
                });
            })/>
            <h4>"Pièces"</h4>
            <ChampTexte id=format!("rsv-pieces-{id}") libelle="Pièces copiées" genre="number" valeur=pieces/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Ok(n) = pieces.get_untracked().trim().parse::<i32>() else { return };
                ecriture.lancer(async move { session::client().voyage_reprise_pieces(id, n).await.map(|()| "Pièces enregistrées.".to_string()) });
            })>"Enregistrer les pièces"</Bouton>
            <h4>"Dérogation"</h4>
            <ChampTexte id=format!("rsv-motif-{id}") libelle="Motif (les blocages absolus ne se lèvent pas)" valeur=motif/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let m = motif.get_untracked();
                ecriture.lancer(async move { session::client().voyage_reprise_deroger(id, &m).await.map(|()| "Dérogation enregistrée.".to_string()) });
            })>"Déroger"</Bouton>
            <h4>"Bascule"</h4>
            {move || confirme.get().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Après la bascule, ce séjour se gère dans ScolIA. L'ancienne application ne doit plus le modifier."/>
            })}
            <Bouton on_click=Callback::new(move |_| {
                if !confirme.get_untracked() {
                    confirme.set(true);
                    return;
                }
                ecriture.lancer(async move { session::client().voyage_reprise_basculer(id).await.map(|_| "Séjour basculé dans ScolIA.".to_string()) });
            })>{move || if confirme.get() { "Confirmer la bascule" } else { "Basculer dans ScolIA" }}</Bouton>
        })}
        {deja.then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ecriture.lancer(async move { session::client().voyage_reprise_retour_arriere(id).await.map(|()| "Retour à l'ancienne application.".to_string()) });
            })>"Revenir en arrière"</Bouton>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepte_une_liste_ou_un_objet_et_refuse_le_reste() {
        assert!(sejours_du_fichier(br#"[{"source_id":"1"}]"#).is_ok());
        assert!(sejours_du_fichier(br#"{"sejours":[{"source_id":"1"}]}"#).is_ok());
        assert!(sejours_du_fichier(b"[]").is_err());
        assert!(sejours_du_fichier(br#"{"a":1}"#).is_err());
        assert!(sejours_du_fichier(b"x").is_err());
    }

    #[test]
    fn le_rapport_dit_les_refus_et_les_accords() {
        let r = RapportSejoursDto {
            refus_des_familles: 2,
            accords_a_attester: 3,
            ..Default::default()
        };
        let t = resume_rapport(&r);
        assert!(t.contains("2 refus") && t.contains("3 accord"));
    }
}
