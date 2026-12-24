//! Fenêtres de saisie de la répartition des services : intervenant, suppléant, clôture, heures, fin et correction
//! d'une intervention, création d'un service. Chaque fenêtre ne fait que lire les champs avec `modele`, envoyer au
//! serveur et annoncer le résultat ; le serveur reste l'autorité (droits, unicité, suppléance, cloisonnement).

use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_services::ModifierServiceBody;
use ent_types::structure_offre::MatiereDto;
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    construire_creation, construire_intervenant, construire_suppleant, lire_date, lire_heures,
    SaisieService, MODALITES, MOTIFS_CORRECTION, NATURES, ORIGINES_SUPPLEANCE,
};
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Ce que les fenêtres demandent au serveur et qui ne dépend pas de l'année affichée.
#[derive(Clone, Debug)]
pub struct Referentiels {
    pub agents: Vec<AgentResumeDto>,
    pub matieres: Vec<MatiereDto>,
}

pub async fn charger_referentiels() -> Result<Referentiels, ApiError> {
    let client = session::client();
    let agents = client.annuaire_personnel("", "actif").await?;
    let matieres = client.matieres_structure(false).await?;
    Ok(Referentiels { agents, matieres })
}

/// Cible d'une fenêtre : l'identifiant visé et la phrase qui le décrit (service ou intervention).
#[derive(Clone, Debug, PartialEq)]
pub struct Choix {
    pub id: Uuid,
    pub titre: String,
    pub heures: Option<f64>,
}

/// Une fenêtre : sa cible et son état d'ouverture.
pub struct Fenetre {
    pub cible: RwSignal<Option<Choix>>,
    pub ouvert: RwSignal<bool>,
}

impl Clone for Fenetre {
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for Fenetre {}

impl Fenetre {
    pub fn nouvelle() -> Self {
        Self {
            cible: RwSignal::new(None),
            ouvert: RwSignal::new(false),
        }
    }

    pub fn ouvrir(&self, c: Choix) {
        self.cible.set(Some(c));
        self.ouvert.set(true);
    }

    fn titre(&self) -> Signal<String> {
        let c = self.cible;
        Signal::derive(move || c.get().map(|x| x.titre).unwrap_or_default())
    }
}

/// Toutes les fenêtres de l'écran (une seule instance, ouverte depuis les cartes de services).
#[derive(Clone, Copy)]
pub struct Fenetres {
    pub intervenant: Fenetre,
    pub suppleant: Fenetre,
    pub clore: Fenetre,
    pub heures: Fenetre,
    pub terminer: Fenetre,
    pub corriger: Fenetre,
    pub annuler: Fenetre,
    pub ouvrir: Fenetre,
}

impl Fenetres {
    pub fn nouvelles() -> Self {
        Self {
            intervenant: Fenetre::nouvelle(),
            suppleant: Fenetre::nouvelle(),
            clore: Fenetre::nouvelle(),
            heures: Fenetre::nouvelle(),
            terminer: Fenetre::nouvelle(),
            corriger: Fenetre::nouvelle(),
            annuler: Fenetre::nouvelle(),
            ouvrir: Fenetre::nouvelle(),
        }
    }
}

fn options_agents(r: &Referentiels) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un agent".to_string())];
    v.extend(
        r.agents
            .iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())),
    );
    v
}

fn options_table(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// Une écriture à la fois : la saisie reste affichée tant que la précédente n'est pas terminée.
fn occupe(ecriture: Ecriture, erreur: RwSignal<Option<String>>) -> bool {
    let occupe = ecriture.en_cours.get_untracked();
    if occupe {
        erreur.set(Some(
            "Une autre opération est en cours : réessayez dans un instant.".to_string(),
        ));
    }
    occupe
}

fn jour_texte() -> String {
    aujourdhui().format("%Y-%m-%d").to_string()
}

/// Pose le jour courant dans un champ à chaque ouverture (jamais dans le HTML rendu par le serveur).
fn jour_a_l_ouverture(ouvert: RwSignal<bool>, champ: RwSignal<String>) {
    Effect::new(move |_| {
        if ouvert.get() {
            champ.set(jour_texte());
        }
    });
}

/// Envoie la saisie d'une fenêtre : elle ne se ferme qu'au succès ; un refus s'y affiche et rien n'est à ressaisir.
fn envoyer_saisie<F>(
    ecriture: Ecriture,
    ouvert: RwSignal<bool>,
    erreur: RwSignal<Option<String>>,
    futur: F,
) where
    F: std::future::Future<Output = Result<String, ApiError>> + 'static,
{
    ecriture.lancer(async move {
        match futur.await {
            Ok(message) => {
                ouvert.try_set(false);
                Ok(message)
            }
            Err(e) => {
                erreur.try_set(Some(message_echec(e.clone())));
                Err(e)
            }
        }
    });
}

#[component]
fn Formulaire(
    erreur: RwSignal<Option<String>>,
    libelle_envoi: &'static str,
    ouvert: RwSignal<bool>,
    on_envoyer: Callback<()>,
    children: Children,
) -> impl IntoView {
    // Une fenêtre rouverte n'affiche pas le refus de la saisie précédente.
    Effect::new(move |_| {
        if ouvert.get() {
            erreur.set(None);
        }
    });
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); on_envoyer.run(()); }>
            {children()}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire soumettre=true>{libelle_envoi}</Bouton>
            </div>
        </form>
    }
}

#[component]
pub fn DialogueIntervenant(
    fenetre: Fenetre,
    refs: LocalResource<Result<Referentiels, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let titre = fenetre.titre();
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Ajouter un intervenant" id="srv-intervenant">
            <p>{move || titre.get()}</p>
            {move || match refs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des agents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormIntervenant fenetre=fenetre refs=r ecriture=ecriture/> }.into_any(),
            }}
        </Dialogue>
    }
}

#[component]
fn FormIntervenant(fenetre: Fenetre, refs: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let nature = RwSignal::new("titulaire".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if fenetre.ouvert.get() {
            agent.set(String::new());
        }
    });
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        match construire_intervenant(
            &agent.get_untracked(),
            &nature.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &heures.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(corps) => {
                erreur.set(None);
                envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
                    session::client()
                        .ajouter_intervenant_service(c.id, &corps)
                        .await?;
                    Ok("Intervenant ajouté au service.".to_string())
                });
            }
        }
    });
    view! {
        <Formulaire erreur=erreur libelle_envoi="Ajouter" ouvert=fenetre.ouvert on_envoyer=envoyer>
            <Selection id="srv-int-agent" libelle="Agent" valeur=agent options=options_agents(&refs) requis=true/>
            <Selection id="srv-int-nature" libelle="Nature de l'intervention" valeur=nature options=options_table(&NATURES) requis=true
                aide="Un suppléant se nomme par « Nommer un suppléant »."/>
            <ChampTexte id="srv-int-du" libelle="Premier jour" valeur=du genre="date" aide="Laissez vide pour le début du service."/>
            <ChampTexte id="srv-int-au" libelle="Dernier jour" valeur=au genre="date" aide="Laissez vide si l'intervention n'a pas de fin."/>
            <ChampTexte id="srv-int-heures" libelle="Heures par semaine" valeur=heures genre="text" inputmode="decimal" aide="Laissez vide pour reprendre les heures du service."/>
        </Formulaire>
    }
}

#[component]
pub fn DialogueSuppleant(
    fenetre: Fenetre,
    refs: LocalResource<Result<Referentiels, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let titre = fenetre.titre();
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Nommer un suppléant" id="srv-suppleant">
            <p>{move || titre.get()}</p>
            <p class="texte-attenue">"Pendant la suppléance, le suppléant saisit à la place du titulaire. Rien n'est effacé : le titulaire retrouve tout à son retour."</p>
            {move || match refs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des agents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormSuppleant fenetre=fenetre refs=r ecriture=ecriture/> }.into_any(),
            }}
        </Dialogue>
    }
}

#[component]
fn FormSuppleant(fenetre: Fenetre, refs: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let origine = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    jour_a_l_ouverture(fenetre.ouvert, du);
    Effect::new(move |_| {
        if fenetre.ouvert.get() {
            agent.set(String::new());
            au.set(String::new());
            origine.set(String::new());
            erreur.set(None);
        }
    });
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        match construire_suppleant(
            &agent.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &origine.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(corps) => {
                erreur.set(None);
                envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
                    session::client()
                        .nommer_suppleant_service(c.id, &corps)
                        .await?;
                    Ok("Suppléant nommé.".to_string())
                });
            }
        }
    });
    view! {
        <Formulaire erreur=erreur libelle_envoi="Nommer" ouvert=fenetre.ouvert on_envoyer=envoyer>
            <Selection id="srv-sup-agent" libelle="Suppléant" valeur=agent options=options_agents(&refs) requis=true/>
            <ChampTexte id="srv-sup-du" libelle="Premier jour" valeur=du genre="date" requis=true/>
            <ChampTexte id="srv-sup-au" libelle="Dernier jour" valeur=au genre="date" aide="Laissez vide : la suppléance dure jusqu'au retour du titulaire."/>
            <Selection id="srv-sup-origine" libelle="Pourquoi" valeur=origine options=options_table(&ORIGINES_SUPPLEANCE)/>
        </Formulaire>
    }
}

#[component]
pub fn DialogueClore(fenetre: Fenetre, ecriture: Ecriture) -> impl IntoView {
    let titre = fenetre.titre();
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    jour_a_l_ouverture(fenetre.ouvert, au);
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        match lire_date(&au.get_untracked()) {
            None => erreur.set(Some("Indiquez le dernier jour du service.".to_string())),
            Some(jour) => {
                erreur.set(None);
                envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
                    session::client()
                        .clore_service_personnel(c.id, jour)
                        .await?;
                    Ok("Service clos.".to_string())
                });
            }
        }
    });
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Clore le service" id="srv-clore">
            <p>{move || titre.get()}</p>
            <p class="texte-attenue">"Les interventions en cours s'arrêtent le même jour. Les évaluations et le cahier de textes restent consultables."</p>
            <Formulaire erreur=erreur libelle_envoi="Clore le service" ouvert=fenetre.ouvert on_envoyer=envoyer>
                <ChampTexte id="srv-clore-au" libelle="Dernier jour du service" valeur=au genre="date" requis=true/>
            </Formulaire>
        </Dialogue>
    }
}

#[component]
pub fn DialogueHeures(fenetre: Fenetre, ecriture: Ecriture) -> impl IntoView {
    let titre = fenetre.titre();
    let heures = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if fenetre.ouvert.get() {
            let h = fenetre
                .cible
                .get_untracked()
                .and_then(|c| c.heures)
                .map(|h| format!("{h}").replace('.', ","))
                .unwrap_or_default();
            heures.set(h);
        }
    });
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        match lire_heures(&heures.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(None) => erreur.set(Some("Indiquez les heures par semaine.".to_string())),
            Ok(Some(h)) => {
                erreur.set(None);
                envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
                    let corps = ModifierServiceBody {
                        heures_hebdo: Some(h),
                        ..ModifierServiceBody::default()
                    };
                    session::client()
                        .modifier_service_personnel(c.id, &corps)
                        .await?;
                    Ok("Heures du service modifiées.".to_string())
                });
            }
        }
    });
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Modifier les heures" id="srv-heures">
            <p>{move || titre.get()}</p>
            <Formulaire erreur=erreur libelle_envoi="Enregistrer" ouvert=fenetre.ouvert on_envoyer=envoyer>
                <ChampTexte id="srv-heures-h" libelle="Heures par semaine" valeur=heures genre="text" inputmode="decimal" requis=true/>
            </Formulaire>
        </Dialogue>
    }
}

#[component]
pub fn DialogueTerminer(fenetre: Fenetre, ecriture: Ecriture) -> impl IntoView {
    let titre = fenetre.titre();
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    jour_a_l_ouverture(fenetre.ouvert, au);
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        match lire_date(&au.get_untracked()) {
            None => erreur.set(Some(
                "Indiquez le dernier jour de l'intervention.".to_string(),
            )),
            Some(jour) => {
                erreur.set(None);
                envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
                    session::client()
                        .terminer_intervention_service(c.id, jour)
                        .await?;
                    Ok("Intervention terminée.".to_string())
                });
            }
        }
    });
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Terminer l'intervention" id="srv-terminer">
            <p>{move || titre.get()}</p>
            <Formulaire erreur=erreur libelle_envoi="Terminer" ouvert=fenetre.ouvert on_envoyer=envoyer>
                <ChampTexte id="srv-terminer-au" libelle="Dernier jour" valeur=au genre="date" requis=true/>
            </Formulaire>
        </Dialogue>
    }
}

#[component]
pub fn DialogueCorriger(fenetre: Fenetre, ecriture: Ecriture) -> impl IntoView {
    let titre = fenetre.titre();
    let motif = RwSignal::new("erreur_saisie".to_string());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(move |_| {
        let Some(c) = fenetre.cible.get_untracked() else {
            return;
        };
        if occupe(ecriture, erreur) {
            return;
        }
        let m = motif.get_untracked();
        if !MOTIFS_CORRECTION.iter().any(|(code, _)| *code == m) {
            erreur.set(Some("Choisissez le motif de la correction.".to_string()));
            return;
        }
        erreur.set(None);
        envoyer_saisie(ecriture, fenetre.ouvert, erreur, async move {
            session::client()
                .corriger_intervention_service(c.id, &m)
                .await?;
            Ok("Intervention annulée : l'erreur reste dans l'historique.".to_string())
        });
    });
    view! {
        <Dialogue ouvert=fenetre.ouvert titre="Annuler une intervention saisie par erreur" id="srv-corriger">
            <p>{move || titre.get()}</p>
            <p class="texte-attenue">"L'intervention n'est jamais effacée : elle est annulée avec son motif, et les saisies déjà faites gardent leur auteur."</p>
            <Formulaire erreur=erreur libelle_envoi="Annuler l'intervention" ouvert=fenetre.ouvert on_envoyer=envoyer>
                <Selection id="srv-corriger-motif" libelle="Motif" valeur=motif options=options_table(&MOTIFS_CORRECTION) requis=true/>
            </Formulaire>
        </Dialogue>
    }
}

/// Création d'un service : classe ou groupe de l'année affichée, matière, modalité, heures, titulaire facultatif.
#[component]
pub fn DialogueCreation(
    ouvert: RwSignal<bool>,
    annee: Signal<Option<Uuid>>,
    cibles: Vec<(String, String)>,
    refs: LocalResource<Result<Referentiels, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <Dialogue ouvert=ouvert titre="Créer un service" id="srv-creation">
            <p class="texte-attenue">"Un service dit qui assure quel cours. Le cours est trouvé ou créé à partir de la classe et de la matière."</p>
            {move || match refs.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des matières et des agents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormCreation ouvert=ouvert annee=annee cibles=cibles.clone() refs=r ecriture=ecriture/> }.into_any(),
            }}
        </Dialogue>
    }
}

#[component]
fn FormCreation(
    ouvert: RwSignal<bool>,
    annee: Signal<Option<Uuid>>,
    cibles: Vec<(String, String)>,
    refs: Referentiels,
    ecriture: Ecriture,
) -> impl IntoView {
    let cible = RwSignal::new(String::new());
    let matiere = RwSignal::new(String::new());
    let modalite = RwSignal::new("cours".to_string());
    let code = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if ouvert.get() {
            cible.set(String::new());
            matiere.set(String::new());
            modalite.set("cours".to_string());
            code.set(String::new());
            heures.set(String::new());
            titulaire.set(String::new());
            du.set(String::new());
            erreur.set(None);
        }
    });
    let mut options_cibles = vec![(String::new(), "Choisir une classe ou un groupe".to_string())];
    options_cibles.extend(cibles);
    let mut options_matieres = vec![(String::new(), "Choisir une matière".to_string())];
    options_matieres.extend(
        refs.matieres
            .iter()
            .map(|m| (m.id.to_string(), m.libelle.clone())),
    );
    let mut options_titulaire = options_agents(&refs);
    options_titulaire[0].1 = "Sans titulaire pour l'instant (service vacant)".to_string();
    let envoyer = Callback::new(move |_| {
        if occupe(ecriture, erreur) {
            return;
        }
        let saisie = SaisieService {
            annee: annee.get_untracked(),
            cible: cible.get_untracked(),
            matiere: matiere.get_untracked(),
            modalite: modalite.get_untracked(),
            code: code.get_untracked(),
            heures: heures.get_untracked(),
            titulaire: titulaire.get_untracked(),
            du: du.get_untracked(),
        };
        match construire_creation(&saisie) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(corps) => {
                erreur.set(None);
                envoyer_saisie(ecriture, ouvert, erreur, async move {
                    session::client().creer_service_personnel(&corps).await?;
                    Ok("Service créé.".to_string())
                });
            }
        }
    });
    view! {
        <Formulaire erreur=erreur libelle_envoi="Créer le service" ouvert=ouvert on_envoyer=envoyer>
            <Selection id="srv-cre-cible" libelle="Classe ou groupe" valeur=cible options=options_cibles requis=true/>
            <Selection id="srv-cre-matiere" libelle="Matière" valeur=matiere options=options_matieres requis=true/>
            <Selection id="srv-cre-modalite" libelle="Modalité" valeur=modalite options=options_table(&MODALITES)/>
            <ChampTexte id="srv-cre-heures" libelle="Heures par semaine" valeur=heures genre="text" inputmode="decimal"/>
            <ChampTexte id="srv-cre-code" libelle="Code (facultatif)" valeur=code genre="text" aide="Distingue deux services de même cours, par exemple « groupe A »."/>
            <Selection id="srv-cre-titulaire" libelle="Titulaire" valeur=titulaire options=options_titulaire/>
            <ChampTexte id="srv-cre-du" libelle="Début du service" valeur=du genre="date" aide="Laissez vide pour le début de l'année."/>
        </Formulaire>
    }
}

#[cfg(test)]
mod tests {
    /// Un refus du serveur ne fait rien perdre : seule `envoyer_saisie` ferme une fenêtre après un envoi.
    #[test]
    fn une_fenetre_ne_se_ferme_qu_au_succes() {
        let source = include_str!("dialogues.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert_eq!(code.matches("ecriture.lancer(").count(), 1);
        assert_eq!(
            code.matches("ouvert.set(false)").count(),
            1,
            "bouton « Annuler » seulement"
        );
        assert_eq!(code.matches("envoyer_saisie(ecriture").count(), 7);
    }
}
