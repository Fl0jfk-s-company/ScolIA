//! Sorties et absences de l'internat (socle 41, lot I3) : décisions du CPE sur les annonces
//! d'absence et les demandes de sortie, arbitrage de la direction, liste de remise du jour avec
//! contrôle du départ et du retour.
//!
//! Routes d'`ent-api/src/internat_sorties.rs`. Le serveur décide des droits, de l'autorisation
//! (moteur d'usages), de l'opposition d'un titulaire et du masquage d'un élève protégé ; l'écran
//! affiche ce qu'il reçoit. Aucun motif ne porte de donnée de santé (R-IT6).

use chrono::NaiveDate;
use ent_types::internat_nuit::PermissionSaisieDto;
use ent_types::internat_sorties::{AbsenceDto, ControleDepartDto, ListeRemiseLigneDto, SortieDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commun::{nom_ligne, use_est_direction};
use super::modele_sorties::{
    a_arbitrer_absence, a_arbitrer_sortie, composer_arbitrage, composer_decision, consigne_remise,
    decisions_absence, decisions_sortie, libelle_statut_absence, libelle_statut_remise,
    libelle_statut_sortie, libelle_type_sortie, periode, personnes_a_proposer, ton_statut,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::periscolaire::{libelles_eleves, nom_eleve as nom_connu};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

#[component]
pub fn PageInternatSorties() -> impl IntoView {
    let absences =
        LocalResource::new(|| async { session::client().absences_internat_a_traiter().await });
    let sorties =
        LocalResource::new(|| async { session::client().sorties_internat_a_traiter().await });
    let recharger = Callback::new(move |_| {
        absences.refetch();
        sorties.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);

    view! {
        <Title text="Sorties et absences de l'internat"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Sorties et absences".to_string()
            sous_titre="Annonces d'absence et demandes de sortie à décider, désaccords à arbitrer, remise des élèves du jour.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p>
            <a href=navigation::INTERNAT>"La nuit"</a>
        </p>
        <section class="ra-section" aria-labelledby="sor-absences">
            <h2 id="sor-absences" class="vs-section-titre">"Absences annoncées à traiter"</h2>
            {move || match absences.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des absences…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| absences.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucune annonce d'absence n'attend de décision."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeAbsences absences=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="sor-sorties">
            <h2 id="sor-sorties" class="vs-section-titre">"Sorties à traiter"</h2>
            {move || match sorties.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des sorties…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sorties.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucune demande de sortie n'attend de décision."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeSorties sorties=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <RemiseDuJour/>
        <PermissionsNuit/>
    }
}

/// Permissions particulières datées (INT-258) : montrées à l'appel de la nuit, l'élève reste attendu.
#[component]
fn PermissionsNuit() -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let heure = RwSignal::new("22:00".to_string());
    let objet = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let liste = LocalResource::new(move || {
        let j = jour.get();
        async move {
            let Ok(j) = NaiveDate::parse_from_str(&j, "%Y-%m-%d") else {
                return Ok((Vec::new(), Default::default()));
            };
            let l = session::client().internat_permissions(j).await?;
            let noms = libelles_eleves(l.iter().map(|p| p.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="sor-permissions">
            <h2 id="sor-permissions" class="vs-section-titre">"Permissions particulières"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="perm-jour" libelle="Nuit du" valeur=jour genre="date"/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des permissions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucune permission" message="Aucune permission particulière cette nuit-là."/> }.into_any(),
                Some(Ok((l, noms))) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| {
                            let nom = nom_connu(&noms, p.eleve_id);
                            let id = p.id;
                            view! {
                                <li class="ui-liste__ligne">
                                    <span class="ui-liste__titre">{format!("{nom} : {} jusqu'à {}", p.objet, p.jusqu_a.format("%H:%M"))}</span>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("Annuler la permission de {nom}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().internat_annuler_permission(id).await?;
                                            Ok("Permission annulée.".to_string())
                                        }))>"Annuler"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RechercheEleve id="perm-eleve" libelle="Élève interne" on_choisir=Callback::new(move |c| eleve.set(Some(c)))/>
            {move || eleve.get().map(|(_, n)| view! { <p role="status">{format!("Élève choisi : {n}")}</p> })}
            <ChampTexte id="perm-heure" libelle="Jusqu'à" valeur=heure genre="time"/>
            <ChampTexte id="perm-objet" libelle="Permission (salle informatique, appel téléphonique…)" valeur=objet/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Some((id, _)), Ok(nuit), Ok(h)) = (
                    eleve.get_untracked(),
                    NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d"),
                    chrono::NaiveTime::parse_from_str(&heure.get_untracked(), "%H:%M"),
                ) else { return };
                let corps = PermissionSaisieDto { eleve_id: id, nuit, jusqu_a: h, objet: objet.get_untracked() };
                ecriture.lancer(async move {
                    session::client().internat_accorder_permission(&corps).await?;
                    Ok("Permission accordée.".to_string())
                });
            })>"Accorder la permission"</Bouton>
        </section>
    }
}

#[component]
fn ListeAbsences(absences: Vec<AbsenceDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <ul class="jvs-liste">
            {absences.into_iter().map(|a| {
                let id = a.id;
                // Un motif par demande : la famille d'un enfant ne lit jamais le motif saisi pour un autre.
                let motif = RwSignal::new(String::new());
                let nom = nom_ligne(&a.prenom, &a.nom, a.protege);
                let decisions = decisions_absence(&a);
                let arbitrer = a_arbitrer_absence(&a);
                view! {
                    <li class="jvs-ligne">
                        <strong>{nom.clone()}</strong>
                        <span class="texte-attenue">{periode(a.du_nuit, a.au_nuit)}</span>
                        <Badge libelle=libelle_statut_absence(&a.statut) ton=ton_statut(&a.statut)/>
                        {a.tardive.then(|| view! { <Badge libelle="Annonce tardive" ton=TonEtat::Avertissement/> })}
                        {a.opposition.then(|| view! { <Badge libelle="Opposition d'un titulaire" ton=TonEtat::Mal/> })}
                        {move || moteur.get().a("internat.sorties.decider").then(|| {
                            let nom = nom.clone();
                            view! {
                                <ZoneTexte id=format!("sor-motif-{id}") libelle=format!("Motif pour {nom} (obligatoire pour un refus ou un arbitrage, lu par la famille, sans donnée de santé)") valeur=motif/>
                                <div class="ra-actions">
                                    {decisions.iter().map(|(code, libelle)| {
                                        let (code, libelle) = (*code, *libelle);
                                        let nom = nom.clone();
                                        view! {
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("{libelle} l'absence de {nom}")
                                                on_click=Callback::new(move |_| {
                                                    match composer_decision(code, &motif.get_untracked()) {
                                                        Err(e) => ecriture.erreur.set(e.into_iter().next().map(|(_, m)| m)),
                                                        Ok(corps) => ecriture.lancer(async move {
                                                            session::client().decider_absence_internat(id, &corps).await?;
                                                            motif.try_set(String::new());
                                                            Ok("Décision enregistrée ; la famille est prévenue.".to_string())
                                                        }),
                                                    }
                                                })>
                                                {libelle}
                                            </Bouton>
                                        }
                                    }).collect_view()}
                                    {arbitrer.then(|| view! { <BoutonsArbitrage cible=Cible::Absence(id) ecriture=ecriture motif=motif nom=nom.clone()/> })}
                                </div>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[derive(Clone, Copy)]
enum Cible {
    Absence(Uuid),
    Sortie(Uuid),
}

#[component]
fn BoutonsArbitrage(
    cible: Cible,
    ecriture: Ecriture,
    motif: RwSignal<String>,
    nom: String,
) -> impl IntoView {
    let direction = use_est_direction();
    view! {
        {move || direction.get().then(|| {
            let nom = nom.clone();
            [("maintenir", "Maintenir le blocage"), ("lever", "Lever le blocage")].into_iter().map(move |(code, libelle)| {
                let nom = nom.clone();
                view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=format!("{libelle} pour {nom}")
                        on_click=Callback::new(move |_| {
                            match composer_arbitrage(code, &motif.get_untracked()) {
                                Err(e) => ecriture.erreur.set(e.into_iter().next().map(|(_, m)| m)),
                                Ok(corps) => ecriture.lancer(async move {
                                    match cible {
                                        Cible::Absence(id) => { session::client().trancher_absence_internat(id, &corps).await?; }
                                        Cible::Sortie(id) => { session::client().trancher_sortie_internat(id, &corps).await?; }
                                    }
                                    motif.try_set(String::new());
                                    Ok("Arbitrage enregistré et tracé.".to_string())
                                }),
                            }
                        })>
                        {libelle}
                    </Bouton>
                }
            }).collect_view()
        })}
    }
}

#[component]
fn ListeSorties(sorties: Vec<SortieDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <ul class="jvs-liste">
            {sorties.into_iter().map(|s| {
                let id = s.id;
                // Un motif par demande : la famille d'un enfant ne lit jamais le motif saisi pour un autre.
                let motif = RwSignal::new(String::new());
                let nom = nom_ligne(&s.prenom, &s.nom, s.protege);
                let decisions = decisions_sortie(&s);
                let arbitrer = a_arbitrer_sortie(&s);
                let retard = s.retard_demande.map(|r| format!("Retour demandé le {}", date_heure_paris(r)));
                view! {
                    <li class="jvs-ligne">
                        <strong>{nom.clone()}</strong>
                        <span>{libelle_type_sortie(&s.type_code)}</span>
                        <span class="texte-attenue">{format!("{} → {}", date_heure_paris(s.debut), date_heure_paris(s.fin_ajustee))}</span>
                        <Badge libelle=libelle_statut_sortie(&s.statut) ton=ton_statut(&s.statut)/>
                        {s.accord_titulaire.then(|| view! { <Badge libelle="Accord du titulaire" ton=TonEtat::Ok/> })}
                        {s.opposition.then(|| view! { <Badge libelle="Opposition d'un titulaire" ton=TonEtat::Mal/> })}
                        {retard.map(|r| view! { <Badge libelle=r ton=TonEtat::Avertissement/> })}
                        {move || moteur.get().a("internat.sorties.decider").then(|| {
                            let nom = nom.clone();
                            view! {
                                <ZoneTexte id=format!("sor-motif-{id}") libelle=format!("Motif pour {nom} (obligatoire pour un refus ou un arbitrage, lu par la famille, sans donnée de santé)") valeur=motif/>
                                <div class="ra-actions">
                                    {decisions.iter().map(|(code, libelle)| {
                                        let (code, libelle) = (*code, *libelle);
                                        let nom = nom.clone();
                                        view! {
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("{libelle} pour {nom}")
                                                on_click=Callback::new(move |_| {
                                                    match composer_decision(code, &motif.get_untracked()) {
                                                        Err(e) => ecriture.erreur.set(e.into_iter().next().map(|(_, m)| m)),
                                                        Ok(corps) => ecriture.lancer(async move {
                                                            session::client().decider_sortie_internat(id, &corps).await?;
                                                            motif.try_set(String::new());
                                                            Ok("Décision enregistrée ; la famille est prévenue.".to_string())
                                                        }),
                                                    }
                                                })>
                                                {libelle}
                                            </Bouton>
                                        }
                                    }).collect_view()}
                                    {arbitrer.then(|| view! { <BoutonsArbitrage cible=Cible::Sortie(id) ecriture=ecriture motif=motif nom=nom.clone()/> })}
                                </div>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

// ---------------------------------------------------------------------------
// Remise du jour
// ---------------------------------------------------------------------------

#[component]
fn RemiseDuJour() -> impl IntoView {
    // Posé dès la création : un `Effect` arriverait après le premier chargement et l'écran resterait sur une date vide.
    let jour_texte = RwSignal::new(aujourdhui().to_string());
    let jour =
        Memo::new(move |_| NaiveDate::parse_from_str(jour_texte.get().trim(), "%Y-%m-%d").ok());
    let liste = LocalResource::new(move || {
        let j = jour.get();
        async move {
            match j {
                Some(j) => session::client().liste_remise_internat(j).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="sor-remise">
            <h2 id="sor-remise" class="vs-section-titre">"Remise des élèves du jour"</h2>
            <RetourEcriture ecriture=ecriture/>
            <div class="jvs-barre">
                <ChampTexte id="sor-jour" libelle="Jour" valeur=jour_texte genre="date"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| liste.refetch())>"Actualiser"</Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la liste de remise…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Date invalide" message="Choisissez un jour valide."/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucun départ" message="Aucun départ n'est prévu ce jour."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|ligne| view! { <LigneRemise ligne=ligne ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRemise(ligne: ListeRemiseLigneDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let nom = nom_ligne(&ligne.prenom, &ligne.nom, ligne.protege);
    let consigne = consigne_remise(&ligne);
    let propositions = personnes_a_proposer(&ligne);
    let choix = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Départ seul, sans remise".to_string())];
    if let Some(p) = &ligne.personne_prevue {
        options.push((
            p.personne_id.to_string(),
            format!("{} {} (prévue)", p.prenom, p.nom),
        ));
    }
    for p in &ligne.personnes_autorisees {
        if ligne.personne_prevue.as_ref().map(|x| x.personne_id) != Some(p.personne_id) {
            options.push((p.personne_id.to_string(), format!("{} {}", p.prenom, p.nom)));
        }
    }
    let (sortie_id, absence_id, statut) = (ligne.sortie_id, ligne.absence_id, ligne.statut.clone());
    let peut_partir = !matches!(
        statut.as_str(),
        "partie" | "rentree" | "annulee" | "refusee"
    );
    let peut_rentrer = statut == "partie" && sortie_id.is_some();
    let selection_id = format!("rem-{}", sortie_id.or(absence_id).unwrap_or_default());
    let libelle_selection = format!("Remis à — {nom}");
    let a_propositions = !propositions.is_empty();
    view! {
        <li class="jvs-ligne">
            <strong>{nom.clone()}</strong>
            <span>{libelle_type_sortie(if absence_id.is_some() { "absence" } else { &ligne.type_code })}</span>
            <span class="texte-attenue">{date_heure_paris(ligne.debut)}</span>
            <Badge libelle=libelle_statut_remise(&ligne) ton=ton_statut(&ligne.statut)/>
            {consigne.map(|c| view! { <Alerte niveau=Niveau::Erreur titre=c/> })}
            {a_propositions.then(|| view! { <span class="texte-attenue">{format!("Peuvent le prendre : {}", propositions.join(", "))}</span> })}
            {move || moteur.get().peut_pointer_internat().then(|| {
                let nom = nom.clone();
                view! {
                    <div class="ra-actions">
                        {peut_partir.then(|| view! {
                            <Selection id=selection_id.clone() libelle=libelle_selection.clone() valeur=choix options=options.clone()/>
                            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                libelle_accessible=format!("Contrôler le départ de {nom}")
                                on_click=Callback::new(move |_| {
                                    let remis = choix.get_untracked().parse::<Uuid>().ok();
                                    let corps = ControleDepartDto { remis_a_personne_id: remis, a: None };
                                    ecriture.lancer(async move {
                                        match (sortie_id, absence_id) {
                                            (Some(s), _) => { session::client().depart_sortie_internat(s, &corps).await?; }
                                            (None, Some(a)) => { session::client().depart_absence_internat(a, &corps).await?; }
                                            (None, None) => {}
                                        }
                                        Ok("Départ contrôlé et enregistré.".to_string())
                                    });
                                })>
                                "Contrôler le départ"
                            </Bouton>
                        })}
                        {peut_rentrer.then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                libelle_accessible=format!("Contrôler le retour de {nom}")
                                on_click=Callback::new(move |_| {
                                    if let Some(s) = sortie_id {
                                        ecriture.lancer(async move {
                                            session::client().retour_sortie_internat(s).await?;
                                            Ok("Retour contrôlé et enregistré.".to_string())
                                        });
                                    }
                                })>
                                "Contrôler le retour"
                            </Bouton>
                        })}
                    </div>
                }
            })}
        </li>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::noyau::droits_moteur::DroitsMoteur;
    use ent_web_api::DroitEffectif;

    fn absence(n: u128, prenom: &str) -> AbsenceDto {
        serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(n), "eleve_id": Uuid::from_u128(n + 100), "nom": "Test", "prenom": prenom, "protege": false,
            "du_nuit": "2026-12-08", "au_nuit": "2026-12-08", "mode": "annonce", "statut": "annoncee", "tardive": false,
            "annonce_qualite": "titulaire", "opposition": false, "cree_le": "2026-12-07T10:00:00Z"
        }))
        .unwrap()
    }

    fn rendu(action: &str) -> String {
        let droits = DroitsMoteur::new(vec![DroitEffectif {
            action: action.into(),
            portee: "etablissement".into(),
            cibles: Vec::new(),
        }]);
        Owner::new().with(|| {
            ent_web_ui::fournir_notifications();
            provide_context(Signal::derive(move || droits.clone()));
            let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
            let absences = vec![absence(1, "Anna"), absence(2, "Bilal")];
            view! { <ListeAbsences absences=absences ecriture=ecriture/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn un_motif_par_demande() {
        let html = rendu("internat.sorties.decider");
        for (n, prenom) in [(1, "Anna"), (2, "Bilal")] {
            let id = format!("id=\"sor-motif-{}\"", Uuid::from_u128(n));
            assert_eq!(html.matches(&id).count(), 1, "{html}");
            assert!(
                html.contains(&format!("Motif pour {prenom} Test")),
                "{html}"
            );
        }
    }

    #[test]
    fn pointer_ne_suffit_pas_pour_decider() {
        let html = rendu("internat.appel");
        assert!(
            !html.contains("sor-motif") && !html.contains("<button"),
            "{html}"
        );
    }
}
