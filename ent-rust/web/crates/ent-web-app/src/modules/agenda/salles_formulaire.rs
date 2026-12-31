//! Formulaire de réservation d'une salle : une date ou une série (dates libres réservées après accord,
//! conflits listés), pour soi ou un collègue, et déplacement d'une réservation existante.

use ent_types::agenda::{ContexteLieux, LieuResume, NouvelleReservation, ReservationVue};
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    completer_reservation, composer_modification, composer_reservation, nom_correspond,
    resume_rapport, Complements, SaisieReservation,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

/// Réservation en cours de modification.
#[derive(Clone, Copy, PartialEq)]
pub struct Edition {
    pub id: Uuid,
    pub serie: bool,
    pub avait_beneficiaire: bool,
}

#[derive(Clone, Copy)]
pub struct Formulaire {
    pub salle: RwSignal<String>,
    pub jour: RwSignal<String>,
    pub debut: RwSignal<String>,
    pub fin: RwSignal<String>,
    pub intitule: RwSignal<String>,
    pub matiere: RwSignal<String>,
    pub classe: RwSignal<String>,
    pub commentaire: RwSignal<String>,
    /// Ce qu'il faut préparer dans la salle (tables, écran…), vu des agents.
    pub mise_en_place: RwSignal<String>,
    pub pour: RwSignal<String>,
    pub repetition: RwSignal<String>,
    pub jusquau: RwSignal<String>,
    pub edition: RwSignal<Option<Edition>>,
    pub erreur: RwSignal<Option<String>>,
    /// Série en conflit : la demande à renvoyer si l'on accepte de ne prendre que les dates libres.
    pub attente: RwSignal<Option<(NouvelleReservation, usize)>>,
}

impl Formulaire {
    pub fn nouveau() -> Self {
        let s = |v: &str| RwSignal::new(v.to_string());
        Self {
            salle: s(""),
            jour: s(""),
            debut: s("14:00"),
            fin: s("15:00"),
            intitule: s(""),
            matiere: s(""),
            classe: s(""),
            commentaire: s(""),
            mise_en_place: s(""),
            pour: s(""),
            repetition: s(""),
            jusquau: s(""),
            edition: RwSignal::new(None),
            erreur: RwSignal::new(None),
            attente: RwSignal::new(None),
        }
    }

    /// Amène le formulaire à l'écran (focus sur l'objet).
    pub fn montrer(&self) {
        #[cfg(target_arch = "wasm32")]
        {
            use leptos::wasm_bindgen::JsCast;
            // Après la fermeture d'une éventuelle boîte de dialogue, qui rend le focus à sa source.
            request_animation_frame(|| {
                if let Some(c) = document()
                    .get_element_by_id("sal-objet")
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = c.focus();
                }
            });
        }
    }

    /// Préremplit avec une réservation : pour la modifier, ou la refaire (copie).
    pub fn reprendre(&self, r: &ReservationVue, modifier: bool, serie: bool) {
        self.salle.set(r.salle_id.to_string());
        self.jour.set(r.jour.to_string());
        self.debut.set(r.heure_debut.format("%H:%M").to_string());
        self.fin.set(r.heure_fin.format("%H:%M").to_string());
        self.intitule.set(r.intitule.clone());
        self.matiere.set(r.matiere.clone().unwrap_or_default());
        self.classe.set(r.classe.clone().unwrap_or_default());
        self.commentaire
            .set(r.commentaire.clone().unwrap_or_default());
        self.mise_en_place
            .set(r.mise_en_place.clone().unwrap_or_default());
        self.pour
            .set(r.pour_user_id.map(|u| u.to_string()).unwrap_or_default());
        self.repetition.set(String::new());
        self.attente.set(None);
        self.erreur.set(None);
        self.edition.set(modifier.then_some(Edition {
            id: r.id,
            serie,
            avait_beneficiaire: r.pour_user_id.is_some(),
        }));
        self.montrer();
    }

    fn envoyer(self, ecriture: Ecriture, peut_choisir: bool) {
        let Ok(salle) = Uuid::parse_str(&self.salle.get_untracked()) else {
            self.erreur.set(Some("Choisissez la salle.".into()));
            return;
        };
        let (jour, debut, fin, intitule, commentaire) = (
            self.jour.get_untracked(),
            self.debut.get_untracked(),
            self.fin.get_untracked(),
            self.intitule.get_untracked(),
            self.commentaire.get_untracked(),
        );
        let edition = self.edition.get_untracked();
        let (matiere, classe, pour, repetition, jusquau) = (
            self.matiere.get_untracked(),
            self.classe.get_untracked(),
            self.pour.get_untracked(),
            self.repetition.get_untracked(),
            self.jusquau.get_untracked(),
        );
        let composee = composer_reservation(&SaisieReservation {
            salle_id: salle,
            jour: &jour,
            heure_debut: &debut,
            heure_fin: &fin,
            intitule: &intitule,
            commentaire: &commentaire,
        })
        .and_then(|n| {
            completer_reservation(
                n,
                &Complements {
                    matiere: &matiere,
                    classe: &classe,
                    pour: &pour,
                    repetition: if edition.is_some() { "" } else { &repetition },
                    jusquau: &jusquau,
                },
            )
        });
        let n = match composee {
            Ok(mut n) => {
                let m = self.mise_en_place.get_untracked().trim().to_string();
                n.mise_en_place = (!m.is_empty()).then_some(m);
                n
            }
            Err(m) => {
                self.erreur.set(Some(m));
                return;
            }
        };
        self.erreur.set(None);
        self.attente.set(None);
        match edition {
            None => self.reserver(ecriture, n),
            Some(e) => {
                let m = composer_modification(&n, e.serie, e.avait_beneficiaire, peut_choisir);
                ecriture.lancer(async move {
                    let r = session::client()
                        .agenda_modifier_reservation(e.id, &m)
                        .await?;
                    Ok(if r.ecrit {
                        let _ = self.edition.try_set(None);
                        "Réservation modifiée.".to_string()
                    } else {
                        resume_rapport(&r).replace("Rien n'est réservé", "Rien n'est modifié")
                    })
                });
            }
        }
    }

    fn reserver(self, ecriture: Ecriture, n: NouvelleReservation) {
        ecriture.lancer(async move {
            let r = session::client().agenda_reserver_lieu(&n).await?;
            if !r.ecrit {
                let libres = r.occurrences.iter().filter(|o| o.conflit.is_none()).count();
                if libres > 0 {
                    let mut partielle = n.clone();
                    partielle.confirmer_partiel = true;
                    let _ = self.attente.try_set(Some((partielle, libres)));
                }
            }
            Ok(resume_rapport(&r))
        });
    }
}

fn options_salles(lieux: &[LieuResume]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir une salle".to_string()))
        .chain(
            lieux
                .iter()
                .filter(|l| l.mode != "jamais")
                .map(|l| (l.salle_id.to_string(), l.libelle.clone())),
        )
        .collect()
}

#[component]
pub fn FormulaireReservation(
    formulaire: Formulaire,
    ecriture: Ecriture,
    lieux: Vec<LieuResume>,
    contexte: ContexteLieux,
) -> impl IntoView {
    let f = formulaire;
    let peut_choisir = contexte.peut_reserver_pour_collegue;
    let collegues: StoredValue<Vec<(String, String)>> = StoredValue::new(
        contexte
            .collegues
            .iter()
            .map(|p| (p.user_id.to_string(), p.nom.clone()))
            .collect(),
    );
    let salles = options_salles(&lieux);
    view! {
        <form
            id="sal-form"
            class="sal-form"
            on:submit=move |ev| {
                ev.prevent_default();
                f.envoyer(ecriture, peut_choisir);
            }
        >
            <h2>{move || match f.edition.get() {
                None => "Réserver",
                Some(e) if e.serie => "Modifier toute la série à venir",
                Some(_) => "Déplacer ou modifier la réservation",
            }}</h2>
            <div class="sal-champs">
                <Selection id="sal-salle" libelle="Salle" valeur=f.salle options=salles requis=true/>
                {move || (!f.edition.get().is_some_and(|e| e.serie)).then(|| view! {
                    <ChampTexte id="sal-jour" libelle="Jour" genre="date" valeur=f.jour requis=true/>
                })}
                <ChampTexte id="sal-debut" libelle="De" genre="time" valeur=f.debut requis=true/>
                <ChampTexte id="sal-fin" libelle="À" genre="time" valeur=f.fin requis=true/>
                <ChampTexte id="sal-objet" libelle="Objet de la réservation" valeur=f.intitule requis=true/>
                <ChampPropose id="sal-matiere" libelle="Matière (facultatif)" valeur=f.matiere propositions=contexte.matieres/>
                <ChampPropose id="sal-classe" libelle="Classe (facultatif)" valeur=f.classe propositions=contexte.classes/>
                <ChampTexte id="sal-commentaire" libelle="Commentaire (visible de vous et du gestionnaire)" valeur=f.commentaire/>
                {move || f.edition.get().is_none().then(|| view! {
                    <ChampTexte id="sal-mise-en-place" libelle="Mise en place à prévoir (facultatif)" valeur=f.mise_en_place/>
                })}
                {peut_choisir.then(|| view! {
                    <ChoixCollegue valeur=f.pour collegues=collegues/>
                })}
                {move || f.edition.get().is_none().then(|| view! {
                    <Selection
                        id="sal-repetition"
                        libelle="Répéter"
                        valeur=f.repetition
                        options=vec![
                            (String::new(), "Une seule fois".to_string()),
                            ("1".to_string(), "Chaque semaine".to_string()),
                            ("2".to_string(), "Toutes les deux semaines".to_string()),
                        ]
                    />
                })}
                {move || (f.edition.get().is_none() && !f.repetition.get().is_empty()).then(|| view! {
                    <ChampTexte id="sal-jusquau" libelle="Jusqu'au" genre="date" valeur=f.jusquau requis=true/>
                })}
            </div>
            {move || f.erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <div class="sal-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                    {move || if f.edition.get().is_some() { "Enregistrer" } else { "Réserver" }}
                </Bouton>
                {move || f.edition.get().is_some().then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| f.edition.set(None))>
                        "Abandonner la modification"
                    </Bouton>
                })}
            </div>
            {move || f.attente.get().map(|(n, libres)| view! {
                <p class="sal-attente" role="status">
                    "Certaines dates sont prises (détail ci-dessus)."
                    <Bouton
                        variante=Variante::Primaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            f.attente.set(None);
                            f.reserver(ecriture, n.clone());
                        })
                    >
                        {format!("Réserver les {libres} dates libres")}
                    </Bouton>
                </p>
            })}
        </form>
    }
}

/// Saisie libre avec les valeurs du référentiel proposées (liste native).
#[component]
fn ChampPropose(
    id: &'static str,
    libelle: &'static str,
    valeur: RwSignal<String>,
    propositions: Vec<String>,
) -> impl IntoView {
    let liste = format!("{id}-liste");
    let avec_liste = (!propositions.is_empty()).then(|| liste.clone());
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=id>{libelle}</label>
            <input
                id=id
                class="ui-champ__controle"
                type="text"
                list=avec_liste
                autocomplete="off"
                prop:value=move || valeur.get()
                on:input=move |ev| valeur.set(event_target_value(&ev))
            />
            <datalist id=liste>
                {propositions.into_iter().map(|p| view! { <option value=p></option> }).collect_view()}
            </datalist>
        </div>
    }
}

/// « Pour » : un champ de recherche resserre la liste des collègues (le choix en cours reste affiché).
#[component]
fn ChoixCollegue(
    valeur: RwSignal<String>,
    collegues: StoredValue<Vec<(String, String)>>,
) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let affiches = move || {
        let q = recherche.get();
        let choisi = valeur.get_untracked();
        collegues.with_value(|l| {
            l.iter()
                .filter(|(id, nom)| *id == choisi || nom_correspond(nom, &q))
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="sal-pour-recherche">"Rechercher un collègue"</label>
            <input
                id="sal-pour-recherche"
                class="ui-champ__controle"
                type="search"
                autocomplete="off"
                prop:value=move || recherche.get()
                on:input=move |ev| recherche.set(event_target_value(&ev))
                // « Entrée » cherche, ne réserve pas.
                on:keydown=move |ev| {
                    if ev.key() == "Enter" {
                        ev.prevent_default();
                    }
                }
            />
        </div>
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="sal-pour">"Pour"</label>
            <select
                id="sal-pour"
                class="ui-champ__controle"
                prop:value=move || valeur.get()
                on:change=move |ev| valeur.set(event_target_value(&ev))
            >
                <option value="">"Moi"</option>
                {move || affiches().into_iter().map(|(id, nom)| {
                    let choisi = id.clone();
                    view! { <option value=id selected=move || valeur.get() == choisi>{nom}</option> }
                }).collect_view()}
            </select>
        </div>
    }
}
