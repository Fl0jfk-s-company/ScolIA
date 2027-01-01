//! Publication de l'emploi du temps (socle 10, lot T5, EDT-150 à EDT-156) : `/web/edt/publications`.
//! Historique des versions d'une année, contrôles et aperçu **sans écriture**, publication en deux temps (annonce aux
//! personnels, puis diffusion aux familles), retour à la version précédente, comparaison de deux versions.
//! Réservé à qui détient `edt.publication_lire` ; publier demande `edt.publier`, revenir en arrière
//! `edt.revenir_version`, un effet le jour même `edt.forcer_conflit`. Le serveur reste l'autorité : l'écran n'applique
//! aucune règle (date d'effet « demain au plus tôt », contrôles bloquants) et affiche ce qu'il répond.

mod complements;
pub mod modele;

use ent_types::edt_t5::{
    ApercuPublicationDto, ControleEdtDto, DifferenceCoursDto, DifferencesVersionsDto,
    VersionHistoriqueDto,
};
use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_api::{bloquants_de, ApiError};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::modules::referentiel_admin::modele::{annee_courante, trier_annees};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;
use complements::{Diffusion, Individuelle, Signalements};
use modele::{
    actions, commande, comparaison_valide, difference_vide, etat_version, fenetre, intitule_cours,
    libelle_etat, libelle_nature, lignes_apercu, options_versions, phrase_controle, phrase_effet,
    phrase_fait, phrase_positions, phrase_resultat, phrase_validite, resume_difference, ton_etat,
    SaisiePublication, MOTIF_MAX,
};

#[component]
pub fn PageEdtPublication() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Publication de l'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Publication de l'emploi du temps".to_string()
            sous_titre="Contrôler, annoncer puis diffuser une version, ou revenir à la précédente.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            // Tant que le moteur n'a pas répondu, rien n'est proposé ; le serveur refuserait de toute façon.
            Some(Ok(_)) if !moteur.get().peut_lire_publications_edt() => {
                view! { <AccesRefuse message="La publication de l'emploi du temps est réservée à la direction et à qui la prépare."/> }.into_any()
            }
            Some(Ok(_)) => view! {
                <p>
                    <LienBouton href="/web/edt/demain".to_string() variante=Variante::Secondaire>"Préparer demain"</LienBouton>
                    <LienBouton href="/web/edt/perturbations".to_string() variante=Variante::Secondaire>"Grève et perturbations"</LienBouton>
                    <LienBouton href="/web/edt/seances".to_string() variante=Variante::Secondaire>"Modifier une séance"</LienBouton>
                    <LienBouton href="/web/edt/atelier".to_string() variante=Variante::Secondaire>"Construire une version"</LienBouton>
                    <LienBouton href="/web/edt/import".to_string() variante=Variante::Secondaire>"Importer un emploi du temps"</LienBouton>
                </p>
                <Annees/>
            }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees =
        LocalResource::new(|| async { session::client().annees_statut().await.map(trier_annees) });
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Créez une année scolaire dans le référentiel avant de publier un emploi du temps."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ChoixAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = annee_courante(&annees)
        .or(annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let valeur = RwSignal::new(defaut);
    let options: Vec<(String, String)> = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{suffixe}", a.libelle))
        })
        .collect();
    view! {
        <div class="epu-annee">
            <Selection id="epu-annee" libelle="Année scolaire" valeur=valeur options=options/>
        </div>
        {move || Uuid::parse_str(&valeur.get()).ok().map(|id| view! { <Versions annee=id/> <Individuelle annee=id/> })}
    }
}

/// Ce qu'une confirmation attend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirmer {
    Publier,
    Diffuser,
    RetirerAnnonce,
    Revenir,
}

/// Retours des lectures (contrôles, aperçu) de la version choisie.
#[derive(Clone, Copy)]
struct Retours {
    controle_fait: RwSignal<bool>,
    bloquants: RwSignal<Vec<ControleEdtDto>>,
    avertissements: RwSignal<Vec<ControleEdtDto>>,
    apercu: RwSignal<Option<ApercuPublicationDto>>,
}

impl Retours {
    fn nouveau() -> Self {
        Self {
            controle_fait: RwSignal::new(false),
            bloquants: RwSignal::new(Vec::new()),
            avertissements: RwSignal::new(Vec::new()),
            apercu: RwSignal::new(None),
        }
    }

    fn effacer(&self) {
        self.controle_fait.set(false);
        self.bloquants.set(Vec::new());
        self.avertissements.set(Vec::new());
        self.apercu.set(None);
    }
}

/// Champs de la publication.
#[derive(Clone, Copy)]
struct Champs {
    a_partir_du: RwSignal<String>,
    au: RwSignal<String>,
    deux_temps: RwSignal<String>,
    provisoire: RwSignal<bool>,
    forcer: RwSignal<bool>,
    motif: RwSignal<String>,
}

impl Champs {
    fn nouveau() -> Self {
        Self {
            a_partir_du: RwSignal::new(String::new()),
            au: RwSignal::new(String::new()),
            deux_temps: RwSignal::new(String::new()),
            provisoire: RwSignal::new(false),
            forcer: RwSignal::new(false),
            motif: RwSignal::new(String::new()),
        }
    }

    fn reinitialiser(&self) {
        self.a_partir_du.set(String::new());
        self.au.set(String::new());
        self.deux_temps.set(String::new());
        self.provisoire.set(false);
        self.forcer.set(false);
        self.motif.set(String::new());
    }

    fn saisie(&self, temporaire: bool) -> SaisiePublication {
        SaisiePublication {
            a_partir_du: self.a_partir_du.get_untracked(),
            au: self.au.get_untracked(),
            deux_temps: match self.deux_temps.get_untracked().as_str() {
                "oui" => Some(true),
                "non" => Some(false),
                _ => None,
            },
            provisoire: self.provisoire.get_untracked(),
            temporaire,
            forcer: self.forcer.get_untracked(),
            motif: self.motif.get_untracked(),
        }
    }
}

#[component]
fn Versions(annee: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().edt_publications(annee).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des versions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune version" message="Aucune version d'emploi du temps n'existe pour cette année : elles se préparent depuis la gestion des créneaux."/>
            }.into_any(),
            Some(Ok(l)) => view! { <CorpsVersions versions=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsVersions(versions: Vec<VersionHistoriqueDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisie = RwSignal::new(None::<Uuid>);
    let retours = Retours::nouveau();
    let champs = Champs::nouveau();
    let a_confirmer = RwSignal::new(None::<Confirmer>);
    let ouvert = RwSignal::new(false);
    let stock = StoredValue::new(versions.clone());
    // Contrôles et aperçu ne font que lire : leur succès ne recharge pas la liste, ce qui reconstruirait
    // ce composant et effacerait la version choisie, la saisie et le résultat à relire avant de publier.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));

    // Changer de version efface ce qu'on avait lu pour la précédente.
    let choisir = Callback::new(move |id: Uuid| {
        retours.effacer();
        champs.reinitialiser();
        choisie.set(Some(id));
    });

    let version_choisie = move || {
        let id = choisie.get()?;
        stock.get_value().into_iter().find(|v| v.id == id)
    };

    let controler = move |apercu: bool| {
        let Some(v) = version_choisie() else { return };
        let temporaire = v.nature == "temporaire";
        let (debut, fin) = match fenetre(&champs.saisie(temporaire)) {
            Ok(f) => f,
            Err(m) => {
                lecture.erreur.set(Some(m));
                return;
            }
        };
        let id = v.id;
        lecture.lancer(async move {
            let client = session::client();
            if apercu {
                let a = client.edt_apercu_publication(id, debut, fin).await?;
                if choisie.get_untracked() != Some(id) {
                    return Ok(autre_version_ouverte());
                }
                if let Some(c) = &a.controles {
                    retours.bloquants.set(c.bloquants.clone());
                    retours.avertissements.set(c.avertissements.clone());
                    retours.controle_fait.set(true);
                }
                retours.apercu.set(Some(a));
                Ok("Aperçu calculé : rien n'a été écrit.".to_string())
            } else {
                let c = client.edt_controler_version(id, debut, fin).await?;
                if choisie.get_untracked() != Some(id) {
                    return Ok(autre_version_ouverte());
                }
                let n = c.bloquants.len();
                retours.bloquants.set(c.bloquants);
                retours.avertissements.set(c.avertissements);
                retours.controle_fait.set(true);
                Ok(if n == 0 {
                    "Contrôles faits : rien ne bloque la publication.".to_string()
                } else {
                    "Contrôles faits : des points bloquent la publication.".to_string()
                })
            }
        });
    };

    let demander = Callback::new(move |c: Confirmer| {
        if c == Confirmer::Publier {
            let temporaire = version_choisie().is_some_and(|v| v.nature == "temporaire");
            if let Err(m) = commande(&champs.saisie(temporaire)) {
                ecriture.erreur.set(Some(m));
                return;
            }
        }
        a_confirmer.set(Some(c));
        ouvert.set(true);
    });

    let executer = Callback::new(move |_| {
        let (Some(c), Some(v)) = (a_confirmer.get_untracked(), version_choisie()) else {
            return;
        };
        let id = v.id;
        let temporaire = v.nature == "temporaire";
        let saisie = champs.saisie(temporaire);
        ecriture.lancer(async move {
            let client = session::client();
            match c {
                Confirmer::Publier => {
                    let cmd = commande(&saisie).map_err(ApiError::Invalide)?;
                    match client.edt_publier_version(id, &cmd).await {
                        Ok(r) => {
                            retours.apercu.set(r.apercu.clone());
                            Ok(phrase_resultat(&r))
                        }
                        Err(e) => {
                            if let Some(r) = bloquants_de(&e) {
                                retours.bloquants.set(r.bloquants);
                                retours.avertissements.set(r.avertissements);
                                retours.controle_fait.set(true);
                                return Err(ApiError::Conflit(
                                    "des contrôles bloquants empêchent la publication".into(),
                                ));
                            }
                            Err(e)
                        }
                    }
                }
                Confirmer::Diffuser => {
                    let r = client.edt_diffuser_version(id).await?;
                    Ok(phrase_resultat(&r))
                }
                Confirmer::RetirerAnnonce => {
                    client.edt_retirer_annonce(id).await?;
                    Ok("Annonce retirée : la version redevient un brouillon.".to_string())
                }
                Confirmer::Revenir => {
                    let (debut, _) = fenetre(&saisie).map_err(ApiError::Invalide)?;
                    match client.edt_retour_arriere(id, debut).await {
                        Ok(r) => Ok(phrase_resultat(&r)),
                        Err(e) => {
                            if let Some(r) = bloquants_de(&e) {
                                retours.bloquants.set(r.bloquants);
                                retours.avertissements.set(r.avertissements);
                                retours.controle_fait.set(true);
                                return Err(ApiError::Conflit(
                                    "des contrôles bloquants empêchent le retour en arrière".into(),
                                ));
                            }
                            Err(e)
                        }
                    }
                }
            }
        });
    });

    let message = Signal::derive(move || {
        let nom = version_choisie().map(|v| v.libelle).unwrap_or_default();
        match a_confirmer.get() {
            Some(Confirmer::Publier) => format!("Publier « {nom} » ?"),
            Some(Confirmer::Diffuser) => {
                format!("Diffuser « {nom} » maintenant aux familles et aux élèves ?")
            }
            Some(Confirmer::RetirerAnnonce) => format!("Retirer l'annonce de « {nom} » ?"),
            Some(Confirmer::Revenir) => format!("Revenir à la version précédente de « {nom} » ?"),
            None => String::new(),
        }
    });
    let rappel = Signal::derive(move || {
        match a_confirmer.get() {
        Some(Confirmer::Publier) => "Les personnels sont prévenus ; en deux temps, les familles le sont ensuite. Le passé ne change pas.".to_string(),
        Some(Confirmer::Diffuser) => "Un message part à chaque élève et à chaque famille concernés. Cette action ne s'annule que par un retour à la version précédente.".to_string(),
        Some(Confirmer::RetirerAnnonce) => "Les personnels ne voient plus l'annonce ; rien n'a changé pour les familles.".to_string(),
        Some(Confirmer::Revenir) => "Une copie de la version précédente prend effet au plus tôt demain ; les séances passées ne changent pas.".to_string(),
        None => String::new(),
    }
    });
    let versions_comparables = versions.clone();
    view! {
        <RetourEcriture ecriture=lecture/>
        <section class="epu-section" aria-labelledby="epu-historique">
            <h2 id="epu-historique" class="vs-section-titre">"Versions"</h2>
            <ul class="epu-versions">
                {versions.into_iter().map(|v| view! { <CarteVersion version=v choisie=choisie choisir=choisir/> }).collect_view()}
            </ul>
        </section>
        {move || version_choisie().map(|v| view! {
            <PanneauVersion
                version=v
                champs=champs
                retours=retours
                ecriture=ecriture
                lecture=lecture
                lire=Callback::new(controler)
                demander=demander
                peut_publier=Signal::derive(move || moteur.get().peut_publier_edt())
                peut_revenir=Signal::derive(move || moteur.get().peut_revenir_version_edt())
            />
        })}
        <Comparaison versions=versions_comparables/>
        <ConfirmationDetaillee
            ouvert=ouvert
            id="epu-confirmer"
            titre="Confirmer"
            message=message
            rappel=rappel
            on_confirmer=executer
        />
    }
}

/// Le résultat d'une version ne s'affiche jamais sous une autre, ouverte pendant le calcul.
fn autre_version_ouverte() -> String {
    "Une autre version a été ouverte pendant le calcul : résultat ignoré.".to_string()
}

#[component]
fn CarteVersion(
    version: VersionHistoriqueDto,
    choisie: RwSignal<Option<Uuid>>,
    choisir: Callback<Uuid>,
) -> impl IntoView {
    let id = version.id;
    let etat = etat_version(&version);
    let validite = phrase_validite(&version);
    let titre = format!("{} — {}", version.libelle, libelle_nature(&version.nature));
    let pour_voir = titre.clone();
    let titre_aria = titre.clone();
    let diffusion = version
        .diffusion_familles_le
        .filter(|_| matches!(etat, modele::EtatVersion::Annoncee))
        .map(|d| format!("Diffusion aux familles prévue le {}.", date_heure_paris(d)));
    let faits = version.faits.clone();
    view! {
        <li class="epu-version" aria-label=titre_aria>
            <div class="epu-version__tete">
                <strong>{titre}</strong>
                <Badge libelle=libelle_etat(etat) ton=ton_etat(etat)/>
                {version.provisoire.then(|| view! { <Badge libelle="Provisoire" ton=ent_web_ui::TonEtat::Avertissement/> })}
            </div>
            <p class="texte-attenue">{validite}</p>
            {diffusion.map(|d| view! { <p class="texte-attenue">{d}</p> })}
            {(!faits.is_empty()).then(|| view! {
                <details class="epu-faits">
                    <summary>{format!("Historique ({})", faits.len())}</summary>
                    <ul>
                        {faits.into_iter().map(|f| {
                            let quand = date_heure_paris(f.le);
                            let motif = f.forcage_motif.clone();
                            view! {
                                <li>
                                    {format!("{} — {quand}", phrase_fait(&f))}
                                    {f.decalee.then_some(" (reportée au lendemain)")}
                                    {motif.map(|m| format!(" · effet le jour même : {m}"))}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </details>
            })}
            <div class="epu-actions">
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Ouvrir : {pour_voir}")
                    desactive=Signal::derive(move || choisie.get() == Some(id))
                    on_click=Callback::new(move |_| choisir.run(id))
                >
                    "Ouvrir"
                </Bouton>
            </div>
        </li>
    }
}

#[component]
fn PanneauVersion(
    version: VersionHistoriqueDto,
    champs: Champs,
    retours: Retours,
    ecriture: Ecriture,
    lecture: Ecriture,
    lire: Callback<bool>,
    demander: Callback<Confirmer>,
    #[prop(into)] peut_publier: Signal<bool>,
    #[prop(into)] peut_revenir: Signal<bool>,
) -> impl IntoView {
    let id = version.id;
    let etat = etat_version(&version);
    let mut a = actions(etat);
    a.revenir = a.revenir && modele::retour_possible(&version);
    let temporaire = version.nature == "temporaire";
    let titre = version.libelle.clone();
    let occupe = Signal::derive(move || ecriture.en_cours.get() || lecture.en_cours.get());
    view! {
        <section class="epu-section" aria-labelledby="epu-panneau">
            <h2 id="epu-panneau" class="vs-section-titre">{format!("« {titre} »")}</h2>
            {(!(a.controler || a.diffuser || a.retirer_annonce || a.revenir)).then(|| view! {
                <p class="texte-attenue">
                    "Cette version n'est plus modifiable : elle ne peut que servir de base à une comparaison."
                </p>
            })}
            {(a.publier || a.controler || a.revenir).then(|| view! {
                <fieldset class="epu-champs">
                    <legend>{if a.revenir { "Retour en arrière" } else { "Prise d'effet" }}</legend>
                    <ChampTexte
                        id="epu-effet"
                        libelle=if a.revenir { "À partir du (facultatif)" } else { "Premier jour d'effet (facultatif)" }
                        valeur=champs.a_partir_du
                        genre="date"
                        aide="Sans date : demain. Une date passée ou du jour est reportée à demain."
                    />
                    {(temporaire && !a.revenir).then(|| view! {
                        <ChampTexte
                            id="epu-fin"
                            libelle="Dernier jour de la version temporaire"
                            valeur=champs.au
                            genre="date"
                            requis=true
                        />
                    })}
                    {a.publier.then(|| view! {
                        <Selection id="epu-deux-temps" libelle="Annonce" valeur=champs.deux_temps options=vec![
                            (String::new(), "Selon le réglage de l'établissement".to_string()),
                            ("oui".to_string(), "En deux temps : personnels d'abord, familles ensuite".to_string()),
                            ("non".to_string(), "En un temps : tout le monde à la publication".to_string()),
                        ]/>
                        <Case id="epu-provisoire" libelle="Emploi du temps provisoire de rentrée (mention portée aux messages)" coche=champs.provisoire/>
                        <Case id="epu-forcer" libelle="Effet le jour même (direction, motif obligatoire)" coche=champs.forcer/>
                        {move || champs.forcer.get().then(|| view! {
                            <ChampTexte
                                id="epu-motif"
                                libelle="Motif de l'effet le jour même"
                                valeur=champs.motif
                                aide=format!("{MOTIF_MAX} caractères au plus ; les séances déjà commencées ne bougent pas.")
                                requis=true
                            />
                        })}
                    })}
                </fieldset>
            })}
            <div class="epu-actions">
                {a.controler.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=occupe on_click=Callback::new(move |_| lire.run(false))>"Contrôler"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=occupe on_click=Callback::new(move |_| lire.run(true))>"Voir l'aperçu"</Bouton>
                })}
                {a.publier.then(|| view! {
                    <Bouton
                        variante=Variante::Primaire
                        desactive=Signal::derive(move || occupe.get() || !peut_publier.get())
                        on_click=Callback::new(move |_| demander.run(Confirmer::Publier))
                    >
                        "Publier"
                    </Bouton>
                })}
                {a.diffuser.then(|| view! {
                    <Bouton
                        variante=Variante::Primaire
                        desactive=Signal::derive(move || occupe.get() || !peut_publier.get())
                        on_click=Callback::new(move |_| demander.run(Confirmer::Diffuser))
                    >
                        "Diffuser maintenant"
                    </Bouton>
                })}
                {a.retirer_annonce.then(|| view! {
                    <Bouton
                        variante=Variante::Danger
                        desactive=Signal::derive(move || occupe.get() || !peut_revenir.get())
                        on_click=Callback::new(move |_| demander.run(Confirmer::RetirerAnnonce))
                    >
                        "Retirer l'annonce"
                    </Bouton>
                })}
                {a.revenir.then(|| view! {
                    <Bouton
                        variante=Variante::Danger
                        desactive=Signal::derive(move || occupe.get() || !peut_revenir.get())
                        on_click=Callback::new(move |_| demander.run(Confirmer::Revenir))
                    >
                        "Revenir à la version précédente"
                    </Bouton>
                })}
            </div>
            {a.diffuser.then(|| view! {
                <Diffusion version=id ecriture=ecriture peut=peut_publier/>
                <Signalements version=id peut=peut_publier/>
            })}
            <ResultatLectures retours=retours/>
        </section>
    }
}

#[component]
fn ResultatLectures(retours: Retours) -> impl IntoView {
    view! {
        {move || {
            let bloquants = retours.bloquants.get();
            (!bloquants.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Erreur titre="Ces points empêchent la publication">
                    <ul>{bloquants.iter().map(|c| view! { <li>{phrase_controle(c)}</li> }).collect_view()}</ul>
                </Alerte>
            })
        }}
        {move || {
            let avertissements = retours.avertissements.get();
            (!avertissements.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="À vérifier (n'empêche pas la publication)">
                    <ul>{avertissements.iter().map(|c| view! { <li>{phrase_controle(c)}</li> }).collect_view()}</ul>
                </Alerte>
            })
        }}
        {move || (retours.controle_fait.get() && retours.bloquants.get().is_empty() && retours.avertissements.get().is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Succes titre="Contrôles faits : aucun point à signaler"/>
        })}
        {move || retours.apercu.get().map(|a| view! { <Apercu apercu=a/> })}
    }
}

#[component]
fn Apercu(apercu: ApercuPublicationDto) -> impl IntoView {
    let effet = phrase_effet(&apercu);
    let diffusion = apercu
        .diffusion_le
        .map(|d| format!("Diffusion aux familles prévue le {}.", date_heure_paris(d)));
    let deux_temps = if apercu.deux_temps {
        "En deux temps : les personnels sont prévenus d'abord, les familles ensuite."
    } else {
        "En un temps : tout le monde est prévenu à la publication."
    };
    view! {
        <div class="epu-apercu" role="region" aria-label="Aperçu de la publication">
            <h3>"Aperçu : rien n'a été écrit"</h3>
            <p>{effet}</p>
            <p class="texte-attenue">{deux_temps}</p>
            {diffusion.map(|d| view! { <p class="texte-attenue">{d}</p> })}
            <dl class="epu-chiffres">
                {lignes_apercu(&apercu).into_iter().map(|(l, v)| view! {
                    <div class="epu-chiffre"><dt>{l}</dt><dd>{v}</dd></div>
                }).collect_view()}
            </dl>
            {(apercu.modifications_a_revoir > 0).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Des modifications ponctuelles sont à revoir">
                    <p>"Elles portent sur des séances retirées ou modifiées par cette publication."</p>
                </Alerte>
            })}
        </div>
    }
}

#[component]
fn Comparaison(versions: Vec<VersionHistoriqueDto>) -> impl IntoView {
    let options = options_versions(&versions);
    let de = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let difference = RwSignal::new(None::<DifferencesVersionsDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let mut choix = vec![(String::new(), "Choisir…".to_string())];
    choix.extend(options);
    let comparer = move |_| {
        let (a, b) = match comparaison_valide(&de.get_untracked(), &vers.get_untracked()) {
            Ok(x) => x,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        ecriture.lancer(async move {
            let d = session::client().edt_differences_versions(a, b).await?;
            let phrase = resume_difference(&d);
            difference.set(Some(d));
            Ok(phrase)
        });
    };
    view! {
        <section class="epu-section" aria-labelledby="epu-comparer">
            <h2 id="epu-comparer" class="vs-section-titre">"Comparer deux versions"</h2>
            <RetourEcriture ecriture=ecriture/>
            <div class="epu-comparer">
                <Selection id="epu-de" libelle="De" valeur=de options=choix.clone()/>
                <Selection id="epu-vers" libelle="Vers" valeur=vers options=choix/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(comparer)>
                    "Comparer"
                </Bouton>
            </div>
            {move || difference.get().map(|d| view! { <Difference difference=d/> })}
        </section>
    }
}

#[component]
fn Difference(difference: DifferencesVersionsDto) -> impl IntoView {
    let resume = resume_difference(&difference);
    let vide = difference_vide(&difference);
    view! {
        <div class="epu-difference" role="region" aria-label="Différences entre les deux versions">
            <p role="status">{resume}</p>
            {vide.then(|| view! { <p class="texte-attenue">"Les deux versions placent les cours de la même façon."</p> })}
            <ListeCours titre="Cours ajoutés" cours=difference.ajoutes/>
            <ListeCours titre="Cours retirés" cours=difference.retires/>
            <ListeCours titre="Cours modifiés" cours=difference.modifies/>
        </div>
    }
}

#[component]
fn ListeCours(titre: &'static str, cours: Vec<DifferenceCoursDto>) -> impl IntoView {
    (!cours.is_empty()).then(|| {
        view! {
            <h3>{format!("{titre} ({})", cours.len())}</h3>
            <ul class="epu-cours">
                {cours.into_iter().map(|c| {
                    let avant = phrase_positions(&c.avant);
                    let apres = phrase_positions(&c.apres);
                    view! {
                        <li>
                            <strong>{intitule_cours(&c)}</strong>
                            <span class="texte-attenue">{format!(" · avant : {avant} · après : {apres}")}</span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
    })
}
