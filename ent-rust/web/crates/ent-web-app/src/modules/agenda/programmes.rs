//! Programmes d'interventions par classe (socle 19, lot AG6b) : couverture, positionnements, décisions,
//! paramétrage. Personnel seulement ; le serveur décide de tout.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::{NouvelleReservation, RechercheSalle, SalleDispo};
use ent_types::agenda_programmes::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_longue;

fn libelle_statut(code: &str) -> &'static str {
    match code {
        "valide" => "Validé",
        "modifications_demandees" => "À modifier",
        "refuse" => "Refusé",
        "retire" => "Retiré",
        _ => "Proposé",
    }
}

/// « 4e B : 2 sur 3 (1 en attente) ».
fn libelle_couverture(c: &CouvertureClasse) -> String {
    let attente = if c.en_cours > 0 {
        format!(" ({} en attente)", c.en_cours)
    } else {
        String::new()
    };
    format!(
        "{} : {} séance(s) validée(s) sur {}{attente}",
        c.classe, c.validees, c.attendues
    )
}

#[component]
pub fn PageProgrammes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().programmes_interventions().await });
    let choisi = RwSignal::new(None::<Uuid>);
    let intitule = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Programmes d'interventions"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Programmes d'interventions".to_string()
            sous_titre="Éducation à la vie affective, prévention, citoyenneté : qui intervient, dans quelle classe.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des programmes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) => view! {
                {l.peut_parametrer.then(|| view! {
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        let n = NouveauProgramme { intitule: intitule.get_untracked() };
                        ecriture.lancer_unique("Vérifiez la liste avant de recommencer.", async move {
                            let p = session::client().programme_creer(&n).await?;
                            choisi.set(Some(p.id));
                            intitule.set(String::new());
                            Ok("Programme créé : décrivez ses séances.".to_string())
                        });
                    }>
                        <ChampTexte id="prg-intitule" libelle="Nouveau programme" valeur=intitule requis=true/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                            "Créer"
                        </Bouton>
                    </form>
                })}
                {if l.programmes.is_empty() {
                    view! { <EtatVide titre="Aucun programme"/> }.into_any()
                } else {
                    view! {
                        <ul class="agd-elements">
                            {l.programmes
                                .into_iter()
                                .map(|p| {
                                    let id = p.id;
                                    view! {
                                        <li class="agd-element">
                                            <button type="button" class="agd-element__ouvrir" on:click=move |_| choisi.set(Some(id))>
                                                <span class="agd-element__titre">{p.intitule.clone()}</span>
                                                {p.je_gere.then(|| view! { <Badge libelle="Je le gère" ton=TonEtat::Info/> })}
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                    .into_any()
                }}
                {(!l.mes_positionnements.is_empty()).then(|| view! {
                    <section aria-labelledby="prg-miens">
                        <h2 id="prg-miens">"Mes interventions"</h2>
                        <ul>
                            {l.mes_positionnements
                                .into_iter()
                                .map(|m| {
                                    let quand = m.jour.map(date_longue).unwrap_or_else(|| "date à fixer".to_string());
                                    view! {
                                        <li>
                                            {format!("{} · {} · {} · {quand} ", m.classe, m.theme, m.programme)}
                                            <Badge libelle=libelle_statut(&m.statut) ton=TonEtat::Info/>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </section>
                })}
            }
            .into_any(),
        }}
        {move || choisi.get().map(|id| view! { <DetailProgramme id=id/> })}
    }
}

/// Champs du formulaire de positionnement (création ou révision).
#[derive(Clone, Copy)]
struct Champs {
    /// Positionnement en cours de révision.
    revision: RwSignal<Option<Uuid>>,
    seance: RwSignal<String>,
    classe: RwSignal<String>,
    collegue: RwSignal<String>,
    exterieur: RwSignal<String>,
    idee: RwSignal<String>,
    jour: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
    lieu: RwSignal<String>,
    /// Salle à réserver avec l'intervention (vide : aucune réservation).
    salle: RwSignal<String>,
    libres: RwSignal<Vec<SalleDispo>>,
}

impl Champs {
    fn nouveau() -> Self {
        let s = || RwSignal::new(String::new());
        Self {
            revision: RwSignal::new(None),
            seance: s(),
            classe: s(),
            collegue: s(),
            exterieur: s(),
            idee: s(),
            jour: s(),
            debut: s(),
            fin: s(),
            lieu: s(),
            salle: s(),
            libres: RwSignal::new(Vec::new()),
        }
    }

    /// Quitte la révision et remet tous les champs à zéro.
    fn vider(&self) {
        self.revision.set(None);
        for champ in [
            self.seance,
            self.classe,
            self.collegue,
            self.exterieur,
            self.idee,
            self.jour,
            self.debut,
            self.fin,
            self.lieu,
            self.salle,
        ] {
            champ.set(String::new());
        }
        self.libres.set(Vec::new());
    }

    /// Le créneau saisi, pour chercher ou réserver une salle.
    fn creneau(&self) -> Option<RechercheSalle> {
        let s = self.saisie();
        Some(RechercheSalle {
            jour: s.jour?,
            heure_debut: s.heure_debut?,
            heure_fin: s.heure_fin.filter(|f| Some(*f) > s.heure_debut)?,
            capacite_min: None,
            type_salle: None,
        })
    }

    /// La réservation de la salle choisie, avec le lieu repris de son nom.
    fn reservation(&self) -> Option<NouvelleReservation> {
        let salle_id = Uuid::parse_str(&self.salle.get_untracked()).ok()?;
        let c = self.creneau()?;
        Some(NouvelleReservation {
            salle_id,
            jour: c.jour,
            heure_debut: c.heure_debut,
            heure_fin: c.heure_fin,
            intitule: "Intervention en classe".to_string(),
            matiere: None,
            classe: None,
            motif_categorie: Some("enseignement".to_string()),
            effectif: None,
            mise_en_place: None,
            commentaire: None,
            pour_user_id: None,
            serie: None,
            confirmer_partiel: false,
        })
    }

    fn saisie(&self) -> SaisiePositionnement {
        let heure =
            |s: RwSignal<String>| NaiveTime::parse_from_str(&s.get_untracked(), "%H:%M").ok();
        let texte = |s: RwSignal<String>| Some(s.get_untracked()).filter(|t| !t.trim().is_empty());
        SaisiePositionnement {
            classe_id: Uuid::parse_str(&self.classe.get_untracked()).ok(),
            intervenant_user_id: Uuid::parse_str(&self.collegue.get_untracked()).ok(),
            intervenant_externe: texte(self.exterieur),
            idee: texte(self.idee),
            jour: NaiveDate::parse_from_str(&self.jour.get_untracked(), "%Y-%m-%d").ok(),
            heure_debut: heure(self.debut),
            heure_fin: heure(self.fin),
            lieu: texte(self.lieu),
        }
    }
}

#[component]
fn DetailProgramme(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(
            move || async move { session::client().programme_interventions(id).await },
        );
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| detail.refetch()));
    let champs = Champs::nouveau();
    let niveau = RwSignal::new(String::new());
    let rang = RwSignal::new("1".to_string());
    let theme = RwSignal::new(String::new());
    let contrainte = RwSignal::new("libre".to_string());
    let responsable = RwSignal::new(String::new());
    // Séance type en cours de correction (le formulaire d'ajout sert alors à la modifier).
    let modifiee = RwSignal::new(None::<Uuid>);
    let quitter_seance = move || {
        modifiee.set(None);
        niveau.set(String::new());
        rang.set("1".to_string());
        theme.set(String::new());
        contrainte.set("libre".to_string());
    };
    let exporter = move |pdf: bool| {
        ecriture.lancer(async move {
            let client = session::client();
            let (nom, mime, octets) = if pdf {
                (
                    "bilan-interventions.pdf",
                    "application/pdf",
                    client.programme_bilan_pdf(id).await?,
                )
            } else {
                (
                    "couverture-interventions.csv",
                    "text/csv",
                    client.programme_couverture_csv(id).await?,
                )
            };
            match enregistrer_telechargement(nom, mime, &octets) {
                Ok(()) => Ok("Fichier téléchargé.".to_string()),
                Err(m) => Ok(m),
            }
        });
    };

    let personnes = move || -> Vec<(String, String)> {
        match annuaire.get() {
            Some(Ok(l)) => l
                .into_iter()
                .map(|c| (c.user_id.to_string(), c.nom))
                .collect(),
            _ => vec![],
        }
    };

    view! {
        <article class="agd-detail">
            <RetourEcriture ecriture=ecriture/>
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du programme…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
                }
                .into_any(),
                Some(Ok(d)) => {
                    let gere = d.je_gere;
                    let parametre = d.je_parametre;
                    let positionnements = d.positionnements.clone();
                    let classes = d.classes.clone();
                    let responsables: Vec<Uuid> = d.responsables.iter().map(|r| r.id).collect();
                    let noms_responsables = d.responsables.iter().map(|r| r.libelle.clone()).collect::<Vec<_>>().join(", ");
                    let mut choix_seance = vec![(String::new(), "— Séance —".to_string())];
                    choix_seance.extend(d.seances.iter().map(|s| (s.id.to_string(), format!("{} · {}. {}", s.niveau, s.rang, s.theme))));
                    let mut choix_classe = vec![(String::new(), "— Classe (du niveau de la séance) —".to_string())];
                    choix_classe.extend(d.classes.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
                    let mut choix_niveau = vec![(String::new(), "— Niveau —".to_string())];
                    choix_niveau.extend(d.niveaux.iter().map(|n| (n.id.to_string(), n.libelle.clone())));
                    view! {
                        <h2>{d.intitule.clone()}</h2>
                        {(!noms_responsables.is_empty()).then(|| view! { <p>{format!("Responsables : {noms_responsables}")}</p> })}
                        <h3>"Couverture"</h3>
                        <ul>
                            {d.couverture.iter().map(|c| view! { <li>{libelle_couverture(c)}</li> }).collect_view()}
                        </ul>
                        {gere.then(|| view! {
                            <p>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| exporter(false))>
                                    "Exporter la couverture (CSV)"
                                </Bouton>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| exporter(true))>
                                    "Bilan annuel (PDF)"
                                </Bouton>
                            </p>
                        })}
                        <h3>"Séances et interventions"</h3>
                        <ul>
                            {d.seances
                                .clone()
                                .into_iter()
                                .map(|s| {
                                    let contrainte_lib = CONTRAINTES_SEANCE
                                        .iter()
                                        .find(|(c, _)| *c == s.contrainte)
                                        .map(|(_, l)| *l)
                                        .unwrap_or_default();
                                    let ici: Vec<PositionnementVue> = positionnements
                                        .iter()
                                        .filter(|p| p.seance_id == s.id)
                                        .cloned()
                                        .collect();
                                    let classes = classes.clone();
                                    let type_seance = s.clone();
                                    let sid = s.id;
                                    let suppression = RwSignal::new(false);
                                    view! {
                                        <li>
                                            <strong>{format!("{} · séance {} : {}", s.niveau, s.rang, s.theme)}</strong>
                                            <span class="texte-attenue">{format!(" — {contrainte_lib}")}</span>
                                            {parametre.then(|| view! {
                                                <Bouton
                                                    variante=Variante::Discret
                                                    taille=Taille::Compacte
                                                    on_click=Callback::new(move |_| {
                                                        modifiee.set(Some(sid));
                                                        niveau.set(type_seance.niveau_id.to_string());
                                                        rang.set(type_seance.rang.to_string());
                                                        theme.set(type_seance.theme.clone());
                                                        contrainte.set(type_seance.contrainte.clone());
                                                    })
                                                >
                                                    "Modifier la séance"
                                                </Bouton>
                                                <Bouton
                                                    variante=Variante::Discret
                                                    taille=Taille::Compacte
                                                    en_cours=ecriture.en_cours
                                                    on_click=Callback::new(move |_| suppression.set(true))
                                                >
                                                    "Supprimer la séance"
                                                </Bouton>
                                                <Confirmation
                                                    ouvert=suppression
                                                    id=format!("prg-sup-{sid}")
                                                    titre="Supprimer cette séance du programme ?"
                                                    message="Elle ne sera plus attendue dans aucune classe. Impossible tant qu'une intervention y est prévue.".to_string()
                                                    libelle_confirmer="Supprimer"
                                                    libelle_annuler="Retour"
                                                    danger=true
                                                    on_confirmer=Callback::new(move |_| {
                                                        ecriture.lancer(async move {
                                                            session::client().programme_seance_supprimer(sid).await?;
                                                            if modifiee.get_untracked() == Some(sid) {
                                                                quitter_seance();
                                                            }
                                                            Ok("Séance supprimée.".to_string())
                                                        });
                                                    })
                                                />
                                            })}
                                            <ul>
                                                {ici
                                                    .into_iter()
                                                    .map(|p| {
                                                        let pid = p.id;
                                                        let classe = classes
                                                            .iter()
                                                            .find(|c| c.id == p.classe_id)
                                                            .map(|c| c.libelle.clone())
                                                            .unwrap_or_default();
                                                        let quand = p.jour.map(date_longue).unwrap_or_else(|| "date à fixer".to_string());
                                                        let heures = match (p.heure_debut, p.heure_fin) {
                                                            (Some(a), Some(b)) => format!(" {}–{}", a.format("%H:%M"), b.format("%H:%M")),
                                                            _ => String::new(),
                                                        };
                                                        let lieu = p.lieu.clone().map(|l| format!(" · {l}")).unwrap_or_default();
                                                        let a_decider = gere && (p.statut == "propose" || p.statut == "modifications_demandees");
                                                        let modele = p.clone();
                                                        let seance_id = p.seance_id;
                                                        // Motif et confirmations propres à cette ligne.
                                                        let commentaire = RwSignal::new(String::new());
                                                        let refus = RwSignal::new(false);
                                                        let retrait = RwSignal::new(false);
                                                        let qui = format!("{} ({classe}, {quand})", p.intervenant_nom);
                                                        let motif_requis = move || {
                                                            let vide = commentaire.get_untracked().trim().is_empty();
                                                            ecriture.erreur.set(vide.then(|| "Écrivez d'abord le motif sous l'intervention.".to_string()));
                                                            vide
                                                        };
                                                        let decider = move |code: &'static str| {
                                                            let d = DecisionPositionnement {
                                                                decision: code.to_string(),
                                                                commentaire: Some(commentaire.get_untracked()),
                                                            };
                                                            ecriture.lancer(async move {
                                                                session::client().programme_decider(pid, &d).await?;
                                                                Ok("Décision enregistrée.".to_string())
                                                            });
                                                        };
                                                        view! {
                                                            <li>
                                                                <span>{format!("{classe} : {}, {quand}{heures}{lieu} ", p.intervenant_nom)}</span>
                                                                <Badge libelle=libelle_statut(&p.statut) ton=TonEtat::Info/>
                                                                {p.idee.clone().map(|t| view! { <p class="msg__corps">{t}</p> })}
                                                                {p.commentaire.clone().map(|t| view! { <p class="texte-attenue">{t}</p> })}
                                                                {(a_decider || p.je_peux_retirer).then(|| view! {
                                                                    <ChampTexte
                                                                        id=format!("prg-com-{pid}")
                                                                        libelle="Commentaire ou motif"
                                                                        valeur=commentaire
                                                                        aide="Obligatoire pour refuser, demander des modifications ou retirer."
                                                                    />
                                                                })}
                                                                {a_decider.then(|| {
                                                                    [("valide", "Valider"), ("modifications_demandees", "Demander des modifications"), ("refuse", "Refuser")]
                                                                        .into_iter()
                                                                        .map(|(code, l)| view! {
                                                                            <Bouton
                                                                                variante=Variante::Secondaire
                                                                                taille=Taille::Compacte
                                                                                en_cours=ecriture.en_cours
                                                                                on_click=Callback::new(move |_| {
                                                                                    if code != "valide" && motif_requis() {
                                                                                        return;
                                                                                    }
                                                                                    if code == "refuse" {
                                                                                        refus.set(true);
                                                                                    } else {
                                                                                        decider(code);
                                                                                    }
                                                                                })
                                                                            >
                                                                                {l}
                                                                            </Bouton>
                                                                        })
                                                                        .collect_view()
                                                                })}
                                                                {a_decider.then(|| view! {
                                                                    <Confirmation
                                                                        ouvert=refus
                                                                        id=format!("prg-ref-{pid}")
                                                                        titre="Refuser cette intervention ?"
                                                                        message=format!("Le positionnement de {qui} sera refusé, avec votre motif.")
                                                                        libelle_confirmer="Refuser"
                                                                        libelle_annuler="Retour"
                                                                        danger=true
                                                                        on_confirmer=Callback::new(move |_| decider("refuse"))
                                                                    />
                                                                })}
                                                                {p.je_peux_modifier.then(|| view! {
                                                                    <Bouton
                                                                        variante=Variante::Discret
                                                                        taille=Taille::Compacte
                                                                        on_click=Callback::new(move |_| {
                                                                            let heure = |h: Option<NaiveTime>| h.map(|h| h.format("%H:%M").to_string()).unwrap_or_default();
                                                                            champs.vider();
                                                                            champs.revision.set(Some(pid));
                                                                            champs.seance.set(seance_id.to_string());
                                                                            champs.idee.set(modele.idee.clone().unwrap_or_default());
                                                                            champs.jour.set(modele.jour.map(|j| j.to_string()).unwrap_or_default());
                                                                            champs.debut.set(heure(modele.heure_debut));
                                                                            champs.fin.set(heure(modele.heure_fin));
                                                                            champs.lieu.set(modele.lieu.clone().unwrap_or_default());
                                                                        })
                                                                    >
                                                                        "Modifier"
                                                                    </Bouton>
                                                                })}
                                                                {p.je_peux_retirer.then(|| view! {
                                                                    <Bouton
                                                                        variante=Variante::Discret
                                                                        taille=Taille::Compacte
                                                                        en_cours=ecriture.en_cours
                                                                        on_click=Callback::new(move |_| {
                                                                            if !motif_requis() {
                                                                                retrait.set(true);
                                                                            }
                                                                        })
                                                                    >
                                                                        "Retirer"
                                                                    </Bouton>
                                                                    <Confirmation
                                                                        ouvert=retrait
                                                                        id=format!("prg-ret-{pid}")
                                                                        titre="Retirer ce positionnement ?"
                                                                        message=format!("Le positionnement de {qui} sera retiré, avec votre motif.")
                                                                        libelle_confirmer="Retirer"
                                                                        libelle_annuler="Retour"
                                                                        danger=true
                                                                        on_confirmer=Callback::new(move |_| {
                                                                            let r = RetraitPositionnement { motif: commentaire.get_untracked() };
                                                                            ecriture.lancer(async move {
                                                                                session::client().programme_retirer(pid, &r).await?;
                                                                                Ok("Positionnement retiré.".to_string())
                                                                            });
                                                                        })
                                                                    />
                                                                })}
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ul>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                        <form on:submit=move |ev| {
                            ev.prevent_default();
                            let mut saisie = champs.saisie();
                            let reservation = champs.reservation();
                            if let Some(r) = &reservation {
                                if let Some(s) = champs.libres.get_untracked().iter().find(|s| s.salle_id == r.salle_id) {
                                    saisie.lieu = Some(s.libelle.clone());
                                }
                            }
                            let revision = champs.revision.get_untracked();
                            let seance = Uuid::parse_str(&champs.seance.get_untracked()).ok();
                            ecriture.lancer_unique("Vérifiez le programme avant de recommencer.", async move {
                                let client = session::client();
                                match (revision, seance) {
                                    (Some(p), _) => { client.programme_reviser(p, &saisie).await?; }
                                    (None, Some(s)) => { client.programme_positionner(s, &saisie).await?; }
                                    (None, None) => {
                                        return Err(ent_web_api::ApiError::Invalide("choisissez la séance".to_string()));
                                    }
                                }
                                champs.vider();
                                // L'intervention est enregistrée d'abord : un échec de réservation ne la perd pas.
                                let Some(r) = reservation else { return Ok("Enregistré.".to_string()) };
                                Ok(match client.agenda_reserver_lieu(&r).await {
                                    Ok(x) if x.ecrit && x.occurrences.iter().all(|o| o.conflit.is_none()) => "Enregistré, salle réservée.".to_string(),
                                    Ok(x) => format!(
                                        "Enregistré, mais la salle n'est pas réservée : {}",
                                        x.occurrences.iter().filter_map(|o| o.conflit.clone()).collect::<Vec<_>>().join(" ; ")
                                    ),
                                    Err(e) => format!("Enregistré, mais la salle n'est pas réservée : {e}"),
                                })
                            });
                        }>
                            <h3>{move || if champs.revision.get().is_some() { "Modifier l'intervention" } else { "Se positionner" }}</h3>
                            {move || champs.revision.get().is_none().then(|| view! {
                                <Selection id="prg-seance" libelle="Séance" valeur=champs.seance options=choix_seance.clone()/>
                                <Selection id="prg-classe" libelle="Classe" valeur=champs.classe options=choix_classe.clone()/>
                                {gere.then(|| view! {
                                    {move || {
                                        let mut o = vec![(String::new(), "Moi-même".to_string())];
                                        o.extend(personnes());
                                        view! { <Selection id="prg-collegue" libelle="Intervenant" valeur=champs.collegue options=o/> }
                                    }}
                                    <ChampTexte id="prg-exterieur" libelle="Ou intervenant extérieur" valeur=champs.exterieur/>
                                })}
                            })}
                            <ZoneTexte id="prg-idee" libelle="Idée de séance" valeur=champs.idee/>
                            <ChampTexte id="prg-jour" libelle="Jour" genre="date" valeur=champs.jour/>
                            <ChampTexte id="prg-debut" libelle="Début" genre="time" valeur=champs.debut/>
                            <ChampTexte id="prg-fin" libelle="Fin" genre="time" valeur=champs.fin/>
                            <ChampTexte id="prg-lieu" libelle="Salle ou lieu" valeur=champs.lieu/>
                            <Bouton
                                variante=Variante::Discret
                                taille=Taille::Compacte
                                on_click=Callback::new(move |_| {
                                    let Some(q) = champs.creneau() else {
                                        champs.libres.set(Vec::new());
                                        ecriture.lancer(async { Ok("Indiquez le jour, le début et la fin.".to_string()) });
                                        return;
                                    };
                                    ecriture.lancer(async move {
                                        let l = session::client().agenda_rechercher_salles(&q).await?;
                                        let n = l.len();
                                        champs.libres.set(l);
                                        Ok(format!("{n} salle(s) libre(s) sur ce créneau."))
                                    });
                                })
                            >
                                "Voir les salles libres"
                            </Bouton>
                            {move || {
                                let libres = champs.libres.get();
                                (!libres.is_empty()).then(|| {
                                    let mut o = vec![(String::new(), "Ne rien réserver".to_string())];
                                    o.extend(libres.iter().map(|s| (s.salle_id.to_string(), s.libelle.clone())));
                                    view! { <Selection id="prg-salle" libelle="Réserver une salle" valeur=champs.salle options=o/> }
                                })
                            }}
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                                "Enregistrer"
                            </Bouton>
                            {move || champs.revision.get().is_some().then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| champs.vider())>
                                    "Annuler la modification"
                                </Bouton>
                            })}
                        </form>
                        {parametre.then(|| {
                            let avec = responsables.clone();
                            let confirmation = RwSignal::new(false);
                            view! {
                                <form on:submit=move |ev| {
                                    ev.prevent_default();
                                    let Ok(niveau_id) = Uuid::parse_str(&niveau.get_untracked()) else { return };
                                    let n = NouvelleSeanceType {
                                        niveau_id,
                                        rang: rang.get_untracked().trim().parse().unwrap_or(0),
                                        theme: theme.get_untracked(),
                                        contrainte: contrainte.get_untracked(),
                                    };
                                    let cible = modifiee.get_untracked();
                                    ecriture.lancer_unique("Vérifiez les séances avant de recommencer.", async move {
                                        if let Some(s) = cible {
                                            session::client().programme_seance_modifier(s, &n).await?;
                                            quitter_seance();
                                            return Ok("Séance modifiée.".to_string());
                                        }
                                        session::client().programme_seance_ajouter(id, &n).await?;
                                        theme.set(String::new());
                                        Ok("Séance ajoutée.".to_string())
                                    });
                                }>
                                    <h3>{move || if modifiee.get().is_some() { "Modifier la séance" } else { "Ajouter une séance au programme" }}</h3>
                                    {d.niveaux.is_empty().then(|| view! {
                                        <p class="ui-champ__aide">"Aucun niveau n'est défini : chargez la nomenclature nationale dans Référentiel, Structure."</p>
                                    })}
                                    <Selection id="prg-niveau" libelle="Niveau" valeur=niveau options=choix_niveau.clone()/>
                                    <ChampTexte id="prg-rang" libelle="Rang" genre="number" valeur=rang/>
                                    <ChampTexte id="prg-theme" libelle="Thème" valeur=theme requis=true/>
                                    <Selection
                                        id="prg-contrainte"
                                        libelle="Qui peut intervenir"
                                        valeur=contrainte
                                        options=CONTRAINTES_SEANCE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()
                                    />
                                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                                        "Enregistrer la séance"
                                    </Bouton>
                                    {move || modifiee.get().is_some().then(|| view! {
                                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| quitter_seance())>
                                            "Annuler la correction"
                                        </Bouton>
                                    })}
                                </form>
                                <form on:submit=move |ev| {
                                    ev.prevent_default();
                                    let Ok(u) = Uuid::parse_str(&responsable.get_untracked()) else { return };
                                    let mut user_ids = avec.clone();
                                    if !user_ids.contains(&u) {
                                        user_ids.push(u);
                                    }
                                    let r = ResponsablesProgramme { user_ids };
                                    ecriture.lancer(async move {
                                        session::client().programme_responsables(id, &r).await?;
                                        Ok("Responsable désigné.".to_string())
                                    });
                                }>
                                    {move || {
                                        let mut o = vec![(String::new(), "— Choisir —".to_string())];
                                        o.extend(personnes());
                                        view! { <Selection id="prg-resp" libelle="Ajouter un responsable" valeur=responsable options=o/> }
                                    }}
                                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                                        "Désigner"
                                    </Bouton>
                                </form>
                                <Bouton
                                    variante=Variante::Discret
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| confirmation.set(true))
                                >
                                    "Retirer tous les responsables"
                                </Bouton>
                                <Confirmation
                                    ouvert=confirmation
                                    id="prg-resp-retrait"
                                    titre="Retirer tous les responsables ?"
                                    message=format!("Le programme « {} » n'aura plus de responsable désigné.", d.intitule)
                                    libelle_confirmer="Retirer"
                                    libelle_annuler="Retour"
                                    danger=true
                                    on_confirmer=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let r = ResponsablesProgramme { user_ids: vec![] };
                                            session::client().programme_responsables(id, &r).await?;
                                            Ok("Responsables retirés.".to_string())
                                        });
                                    })
                                />
                            }
                        })}
                    }
                    .into_any()
                }
            }}
        </article>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_couverture_se_lit_en_une_phrase() {
        let c = CouvertureClasse {
            classe_id: Uuid::nil(),
            classe: "4e B".into(),
            validees: 2,
            en_cours: 1,
            attendues: 3,
        };
        assert_eq!(
            libelle_couverture(&c),
            "4e B : 2 séance(s) validée(s) sur 3 (1 en attente)"
        );
    }
}
