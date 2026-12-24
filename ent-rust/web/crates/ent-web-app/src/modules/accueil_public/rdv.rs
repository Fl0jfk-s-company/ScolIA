//! `/web/inscriptions/rendez-vous` : rendez-vous pris, réglages par direction et créneaux (`inscriptions.gerer`).

use ent_web_api::types_accueil_public::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    use_notifications, AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide,
    Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::geste;
use super::modele::{adresses_saisies, jour_saisi, libelle_statut, nombre_saisi};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn ton(statut: &str) -> TonEtat {
    match statut {
        "confirme" | "honore" => TonEtat::Ok,
        "a_replanifier" => TonEtat::Avertissement,
        "non_venu" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PageEquipeRendezVous() -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let passes = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let (q, p) = (recherche.get(), passes.get());
        async move { session::client().rdv_inscriptions(&q, p).await }
    });
    let directions = LocalResource::new(|| async { session::client().rdv_directions().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <Title text="Rendez-vous d'inscription"/>
        <EnTetePage titre="Rendez-vous d'inscription" sous_titre="Rendez-vous pris par les familles, créneaux et réglages".to_string()/>
        <p>"Page publique à diffuser : "<a href="/web/rendez-vous-inscription">"/web/rendez-vous-inscription"</a></p>
        <ChampTexte id="rdv-q" libelle="Rechercher (enfant, responsable, adresse)" valeur=recherche genre="search"/>
        <Case id="rdv-passes" libelle="Afficher aussi les rendez-vous passés" coche=passes/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des rendez-vous…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé aux personnes qui gèrent les inscriptions."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun rendez-vous" message="Ouvrez des créneaux ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="pile">{l.into_iter().map(|r| view! { <li><LigneRdv rdv=r recharger=recharger/></li> }).collect_view()}</ul>
            }.into_any(),
        }}
        {move || directions.get().and_then(Result::ok).map(|d| view! {
            <Directions directions=d recharger=Callback::new(move |_| directions.refetch())/>
        })}
    }
}

#[component]
fn LigneRdv(rdv: RdvGestionDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let note = RwSignal::new(rdv.note_interne.clone());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let id = rdv.id;
    let agir = move |action: &'static str| {
        Callback::new(move |_| {
            let b = RdvActionBody {
                action: action.into(),
                message: if action == "note" { note } else { message }.get_untracked(),
                creneau_id: None,
                jour: jour_saisi(&jour.get_untracked()),
                heure: Some(heure.get_untracked()).filter(|h| !h.is_empty()),
            };
            geste(notifications, recharger, async move {
                session::client().agir_rdv_inscription(id, &b).await
            });
        })
    };
    let vivant = rdv.statut == "confirme" || rdv.statut == "a_replanifier";
    let titre = format!(
        "{} — {} {} ({})",
        date_heure_paris(rdv.debut),
        rdv.eleve_prenom,
        rdv.eleve_nom,
        rdv.direction
    );
    let details = [
        (
            "Responsable",
            format!("{} {} {}", rdv.responsable_nom, rdv.email, rdv.telephone),
        ),
        ("Niveau demandé", rdv.niveau.clone()),
        ("Régime", rdv.regime.clone()),
        ("Établissement actuel", rdv.etablissement_origine.clone()),
        ("Fratrie déjà scolarisée", rdv.fratrie.join(", ")),
        ("Mot envoyé à la famille", rdv.mot_famille.clone()),
    ];
    view! {
        <p>
            <strong>{titre}</strong>" "
            <Badge libelle=libelle_statut(&rdv.statut) ton=ton(&rdv.statut)/>
            {rdv.reconfirme.then(|| view! { " "<Badge libelle="Venue confirmée" ton=TonEtat::Ok/> })}
            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Détail"</Bouton>
        </p>
        <Show when=move || ouvert.get()>
            <dl>{details.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| view! { <dt>{*k}</dt><dd>{v.clone()}</dd> }).collect_view()}</dl>
            {rdv.dossier_id.map(|_| view! { <p><a href="/web/inscriptions">"Un dossier d'inscription est rattaché"</a></p> })}
            <ZoneTexte id=format!("note-{id}") libelle="Note interne (jamais envoyée)" valeur=note/>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("note")>"Garder la note"</Bouton>
            {vivant.then(|| view! {
                <ChampTexte id=format!("mot-{id}") libelle="Mot à la famille (facultatif)" valeur=message/>
                <Bouton taille=Taille::Compacte on_click=agir("confirmer")>"Confirmer"</Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("replanifier")>"Demander un autre créneau"</Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("renvoyer")>"Renvoyer le lien"</Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=agir("annuler")>"Annuler"</Bouton>
                <ChampTexte id=format!("jour-{id}") libelle="Déplacer au (jour)" valeur=jour genre="date"/>
                <ChampTexte id=format!("heure-{id}") libelle="Heure" valeur=heure genre="time"/>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("deplacer")>"Déplacer et prévenir"</Bouton>
            })}
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("honore")>"Est venu"</Bouton>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("non_venu")>"N'est pas venu"</Bouton>
        </Show>
    }
}

#[component]
fn Directions(directions: Vec<RdvDirectionDto>, recharger: Callback<()>) -> impl IntoView {
    let choix: Vec<(String, String)> =
        std::iter::once((String::new(), "Nouvelle direction".into()))
            .chain(
                directions
                    .iter()
                    .map(|d| (d.id.to_string(), d.reglages.libelle.clone())),
            )
            .collect();
    let choisie = RwSignal::new(
        directions
            .first()
            .map(|d| d.id.to_string())
            .unwrap_or_default(),
    );
    let directions = StoredValue::new(directions);
    view! {
        <section aria-labelledby="rdv-reglages" class="pile">
            <h2 id="rdv-reglages">"Directions, créneaux et réglages"</h2>
            <Selection id="rdv-dir" libelle="Direction" valeur=choisie options=choix/>
            {move || {
                let id = choisie.get().parse::<Uuid>().ok();
                let d = directions.with_value(|l| l.iter().find(|d| Some(d.id) == id).cloned());
                view! {
                    <Reglages direction=d.clone() recharger=recharger/>
                    {d.map(|d| view! { <Creneaux direction=d.id/> })}
                }
            }}
        </section>
    }
}

#[component]
fn Reglages(direction: Option<RdvDirectionDto>, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let nouveau = direction.is_none();
    let d = direction.map(|d| d.reglages).unwrap_or(RdvDirectionBody {
        actif: true,
        motif: "Rendez-vous d'inscription".into(),
        horizon_jours: 90,
        delai_min_heures: 24,
        annulation_min_heures: 48,
        reconfirmation_jours: 7,
        dossier_obligatoire: true,
        conservation_mois: 12,
        ..Default::default()
    });
    let t = |v: String| RwSignal::new(v);
    let (code, libelle, motif, lieu) = (t(d.code), t(d.libelle), t(d.motif), t(d.lieu));
    let (adresse, telephone, accueil) = (t(d.adresse), t(d.telephone), t(d.texte_accueil));
    let destinataires = t(d.destinataires.join(", "));
    let horizon = t(d.horizon_jours.to_string());
    let delai = t(d.delai_min_heures.to_string());
    let annulation = t(d.annulation_min_heures.to_string());
    let reconfirmation = t(d.reconfirmation_jours.to_string());
    let conservation = t(d.conservation_mois.to_string());
    let actif = RwSignal::new(d.actif);
    let obligatoire = RwSignal::new(d.dossier_obligatoire);
    let enregistrer = Callback::new(move |_| {
        let b = RdvDirectionBody {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            actif: actif.get_untracked(),
            motif: motif.get_untracked(),
            lieu: lieu.get_untracked(),
            adresse: adresse.get_untracked(),
            telephone: telephone.get_untracked(),
            texte_accueil: accueil.get_untracked(),
            destinataires: adresses_saisies(&destinataires.get_untracked()),
            horizon_jours: nombre_saisi(&horizon.get_untracked(), 90),
            delai_min_heures: nombre_saisi(&delai.get_untracked(), 24),
            annulation_min_heures: nombre_saisi(&annulation.get_untracked(), 48),
            reconfirmation_jours: nombre_saisi(&reconfirmation.get_untracked(), 7),
            dossier_obligatoire: obligatoire.get_untracked(),
            conservation_mois: nombre_saisi(&conservation.get_untracked(), 12),
        };
        geste(notifications, recharger, async move {
            session::client()
                .regler_rdv_direction(&b)
                .await
                .map(|_| AccuseDto {
                    message: "Réglages enregistrés.".into(),
                })
        });
    });
    view! {
        <details open=nouveau>
            <summary>"Réglages"</summary>
            {nouveau.then(|| view! { <ChampTexte id="d-code" libelle="Code public (ex. college)" valeur=code/> })}
            <ChampTexte id="d-libelle" libelle="Nom affiché" valeur=libelle/>
            <Case id="d-actif" libelle="Ouverte aux familles" coche=actif/>
            <Case id="d-dossier" libelle="Exiger un dossier de préinscription avant le rendez-vous" coche=obligatoire/>
            <ChampTexte id="d-motif" libelle="Motif (titre de l'invitation)" valeur=motif/>
            <ChampTexte id="d-lieu" libelle="Lieu" valeur=lieu/>
            <ChampTexte id="d-adresse" libelle="Adresse" valeur=adresse/>
            <ChampTexte id="d-tel" libelle="Téléphone" valeur=telephone genre="tel"/>
            <ZoneTexte id="d-accueil" libelle="Texte d'accueil" valeur=accueil/>
            <ChampTexte id="d-dest" libelle="Prévenir (adresses séparées par des virgules)" valeur=destinataires/>
            <ChampTexte id="d-horizon" libelle="Réservation ouverte sur (jours)" valeur=horizon genre="number"/>
            <ChampTexte id="d-delai" libelle="Au plus tard avant le créneau (heures)" valeur=delai genre="number"/>
            <ChampTexte id="d-annul" libelle="Annulation tardive sous (heures) : le créneau n'est pas remis en ligne" valeur=annulation genre="number"/>
            <ChampTexte id="d-reconf" libelle="Demander confirmation (jours avant, 0 = jamais)" valeur=reconfirmation genre="number"/>
            <ChampTexte id="d-conserv" libelle="Effacer les rendez-vous passés après (mois)" valeur=conservation genre="number"/>
            <Bouton on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Creneaux(direction: Uuid) -> impl IntoView {
    let notifications = use_notifications();
    let creneaux = LocalResource::new(move || async move {
        session::client().rdv_creneaux_gestion(direction).await
    });
    let recharger = Callback::new(move |_| creneaux.refetch());
    let t = |v: &str| RwSignal::new(v.to_string());
    let (jour, de, a, duree) = (t(""), t("09:00"), t("12:00"), t("30"));
    let (capacite, hote, semaines) = (t("1"), t(""), t("0"));
    let ajouter = Callback::new(move |_| {
        let Some(j) = jour_saisi(&jour.get_untracked()) else {
            notifications.info("Choisissez un jour.");
            return;
        };
        let b = RdvGenererBody {
            jour: j,
            de: de.get_untracked(),
            a: a.get_untracked(),
            duree_min: nombre_saisi(&duree.get_untracked(), 30),
            capacite: Some(nombre_saisi(&capacite.get_untracked(), 1)),
            hote: hote.get_untracked(),
            semaines_de_plus: nombre_saisi(&semaines.get_untracked(), 0).max(0) as u32,
        };
        geste(notifications, recharger, async move {
            session::client().generer_rdv_creneaux(direction, &b).await
        });
    });
    view! {
        <h3>"Ouvrir des créneaux"</h3>
        <ChampTexte id="g-jour" libelle="Jour" valeur=jour genre="date"/>
        <ChampTexte id="g-de" libelle="De" valeur=de genre="time"/>
        <ChampTexte id="g-a" libelle="À" valeur=a genre="time"/>
        <ChampTexte id="g-duree" libelle="Durée d'un rendez-vous (minutes)" valeur=duree genre="number"/>
        <ChampTexte id="g-cap" libelle="Familles par créneau" valeur=capacite genre="number"/>
        <ChampTexte id="g-hote" libelle="Reçu par (facultatif)" valeur=hote/>
        <ChampTexte id="g-sem" libelle="Répéter sur combien de semaines de plus" valeur=semaines genre="number"/>
        <Bouton on_click=ajouter>"Ajouter"</Bouton>
        {move || creneaux.get().and_then(Result::ok).map(|l| view! {
            <table class="tableau"><caption class="ui-sr">"Créneaux à venir"</caption>
                <thead><tr><th scope="col">"Créneau"</th><th scope="col">"Reçu par"</th><th scope="col">"Pris"</th><th scope="col">"Actions"</th></tr></thead>
                <tbody>{l.into_iter().map(|c| {
                    let (id, ferme) = (c.id, c.ferme);
                    let basculer = Callback::new(move |_| geste(notifications, recharger, async move {
                        session::client().fermer_rdv_creneau(id, !ferme).await
                    }));
                    view! { <tr>
                        <th scope="row">{date_heure_paris(c.debut)}</th>
                        <td>{c.hote}</td>
                        <td>{format!("{} / {}", c.pris, c.capacite)}</td>
                        <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=basculer>{if ferme { "Rouvrir" } else { "Fermer" }}</Bouton></td>
                    </tr> }
                }).collect_view()}</tbody>
            </table>
        })}
    }
}
