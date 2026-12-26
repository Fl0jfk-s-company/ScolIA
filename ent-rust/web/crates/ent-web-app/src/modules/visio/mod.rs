//! Visioconférence (socle 33, lot VI1) : `/web/visio` (« Aujourd'hui en visio ») et `/web/visio/rdv/:id` (essai du
//! matériel, salle d'attente, salle, admission, sortie) pour les rendez-vous de la rencontre parents-professeurs.
//!
//! Le serveur décide de tout. Le jeton du serveur média va de la réponse à l'îlot média sans passer par un signal.

pub mod media;
pub mod modele;

use ent_web_ui::{
    Alerte, Annonce, Bouton, Case, EnTetePage, EtatVide, LienBouton, Niveau, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui, date_heure_paris};
use modele::{
    avec_qui, du_jour, erreur_materiel, issue, libelle_present, mien_a_venir, page_salle,
    personne_a_admettre, EtatMedia, Issue, Present, ATTEND_LE_SERVEUR, RELANCE_ATTENTE_S,
};

// ---------------------------------------------------------------------------
// Aujourd'hui en visio
// ---------------------------------------------------------------------------

#[component]
pub fn PageVisio() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Visio"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Aujourd'hui en visio".to_string()
            sous_titre="Les rendez-vous parents-professeurs réservés peuvent se tenir à distance. La salle ouvre 10 minutes avant l'heure.".to_string()
        />
        {move || droits.get().mes_classes.then(|| view! { <RendezVousEnseignant/> })}
        {move || droits.get().portail_famille.then(|| view! { <RendezVousFamille/> })}
        <section class="ra-section" aria-labelledby="visio-manque">
            <h2 id="visio-manque" class="vs-section-titre">"Pas encore disponible"</h2>
            <ul>
                <li>"La visio depuis une conversation, un cours ou une réunion."</li>
                <li>"Inviter une personne sans compte : aucun lien d'invitation n'est envoyé."</li>
                <li>"Fermer la salle pour tout le monde et enregistrer l'heure de sortie."</li>
                <li>"Enregistrer une séance : rien n'est enregistré."</li>
            </ul>
        </section>
    }
}

#[component]
fn RendezVousEnseignant() -> impl IntoView {
    let creneaux =
        LocalResource::new(|| async { session::client().mes_creneaux_rencontre().await });
    view! {
        <section class="ra-section" aria-labelledby="visio-prof">
            <h2 id="visio-prof" class="vs-section-titre">"Mes rendez-vous du jour (enseignant)"</h2>
            {move || match creneaux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rendez-vous…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creneaux.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) => {
                    let l = du_jour(&l, aujourdhui());
                    if l.is_empty() {
                        view! { <EtatVide titre="Aucun rendez-vous aujourd'hui" message="Vos rendez-vous réservés apparaissent ici le jour même."/> }.into_any()
                    } else {
                        view! {
                            <ul class="jvs-liste">
                                {l.into_iter().map(|c| view! {
                                    <li class="jvs-ligne">
                                        <span><strong>{date_heure_paris(c.debut)}</strong>{format!(" · {}", avec_qui(&c))}</span>
                                        <LienBouton href=page_salle(c.creneau_id) variante=Variante::Primaire taille=Taille::Compacte>
                                            "Ouvrir la salle"
                                        </LienBouton>
                                    </li>
                                }).collect_view()}
                            </ul>
                        }
                        .into_any()
                    }
                }
            }}
        </section>
    }
}

/// Un rendez-vous de la famille : créneau, heure, intitulé.
type RdvFamille = (Uuid, chrono::DateTime<chrono::Utc>, String);

async fn rendez_vous_famille() -> Result<Vec<RdvFamille>, ent_web_api::ApiError> {
    let client = session::client();
    let jour = aujourdhui();
    let mut sortie = Vec::new();
    for r in client.rencontres_famille().await? {
        for e in client.creneaux_famille(r.rencontre_id, r.eleve_id).await? {
            for c in e.creneaux.iter().filter(|c| mien_a_venir(c, jour)) {
                sortie.push((c.id, c.debut, format!("{} · {}", e.nom, r.eleve_prenom)));
            }
        }
    }
    sortie.sort_by_key(|r| r.1);
    sortie.dedup_by_key(|r| r.0);
    Ok(sortie)
}

#[component]
fn RendezVousFamille() -> impl IntoView {
    let rdv = LocalResource::new(rendez_vous_famille);
    view! {
        <section class="ra-section" aria-labelledby="visio-famille">
            <h2 id="visio-famille" class="vs-section-titre">"Mes rendez-vous à venir (famille)"</h2>
            {move || match rdv.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rendez-vous…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rdv.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun rendez-vous réservé" message="Réservez un créneau depuis la page « Rendez-vous »."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|(id, debut, qui)| view! {
                            <li class="jvs-ligne">
                                <span><strong>{date_heure_paris(debut)}</strong>{format!(" · {qui}")}</span>
                                <LienBouton href=page_salle(id) variante=Variante::Primaire taille=Taille::Compacte>
                                    {if a_paris(debut).date() == aujourdhui() { "Rejoindre" } else { "Préparer" }}
                                </LienBouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

// ---------------------------------------------------------------------------
// La salle
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Preparation,
    Attente { hote_absent: bool },
    Salle { hote: bool, avec_serveur: bool },
    Sortie,
}

#[derive(Clone, Copy)]
struct Salle {
    creneau: Uuid,
    phase: RwSignal<Phase>,
    media_etat: RwSignal<EtatMedia>,
    message: RwSignal<Option<String>>,
    annonce: RwSignal<String>,
    occupe: RwSignal<bool>,
    camera: RwSignal<bool>,
    micro: RwSignal<bool>,
    /// Change à chaque sortie : une réponse arrivée après est ignorée.
    tour: StoredValue<u32>,
}

impl Salle {
    /// Demande à entrer. `silencieux` pendant l'attente : la page ne clignote pas.
    fn rejoindre(self, silencieux: bool) {
        if self.occupe.try_get_untracked() != Some(false) {
            return;
        }
        self.occupe.set(true);
        if !silencieux {
            self.message.set(None);
        }
        media::arreter_essai();
        let tour = self.tour.get_value();
        spawn_local(async move {
            let reponse = session::client().visio_rejoindre_rdv(self.creneau).await;
            // La page a été quittée entre-temps : ni caméra ni liaison.
            if self.tour.try_get_value() != Some(tour) {
                return;
            }
            self.occupe.set(false);
            if matches!(reponse, Err(ent_web_api::ApiError::NonConnecte)) {
                self.message
                    .set(Some(message_echec(ent_web_api::ApiError::NonConnecte)));
                return;
            }
            match issue(reponse) {
                Issue::Attente { hote_absent } => self.aller(
                    Phase::Attente { hote_absent },
                    if hote_absent {
                        "L'enseignant n'est pas encore arrivé."
                    } else {
                        "Vous êtes dans la salle d'attente."
                    },
                ),
                Issue::Salle { hote, url, jeton } => {
                    self.aller(
                        Phase::Salle {
                            hote,
                            avec_serveur: true,
                        },
                        "Vous êtes dans la salle.",
                    );
                    media::connecter(
                        url,
                        jeton,
                        self.micro.try_get_untracked().unwrap_or(false),
                        self.camera.try_get_untracked().unwrap_or(false),
                    )
                    .await;
                }
                Issue::SansServeur => {
                    self.media_etat.set(EtatMedia {
                        etat: "attente_serveur".into(),
                        ..EtatMedia::default()
                    });
                    self.aller(
                        Phase::Salle {
                            hote: false,
                            avec_serveur: false,
                        },
                        ATTEND_LE_SERVEUR,
                    );
                }
                Issue::Refus(m) => {
                    self.phase.set(Phase::Preparation);
                    self.message.set(Some(m));
                }
            }
        });
    }

    fn aller(self, phase: Phase, annonce: &str) {
        if self.phase.get_untracked() != phase {
            self.phase.set(phase);
            self.annonce.set(annonce.to_string());
        }
    }

    fn quitter(self, vers: Phase) {
        self.tour.update_value(|t| *t += 1);
        media::quitter();
        self.media_etat.set(EtatMedia::default());
        self.occupe.set(false);
        self.message.set(None);
        self.aller(vers, "Vous avez quitté la salle.");
    }
}

#[component]
pub fn PageSalleVisio() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .get()
            .get("id")
            .and_then(|v| Uuid::parse_str(&v).ok())
    };
    view! {
        <Title text="Salle de visio"/>
        <EnTetePage
            surtitre="Visio".to_string()
            titre="Rendez-vous en visio".to_string()
            sous_titre="Caméra jamais obligatoire. Rien n'est enregistré.".to_string()
        />
        {move || match id() {
            Some(creneau) => view! { <SalleRdv creneau=creneau/> }.into_any(),
            None => view! { <EtatVide titre="Salle introuvable" message="L'adresse de cette salle n'est pas valable."/> }.into_any(),
        }}
        <p><a href="/web/visio">"Retour à « Aujourd'hui en visio »"</a></p>
    }
}

#[component]
fn SalleRdv(creneau: Uuid) -> impl IntoView {
    let salle = Salle {
        creneau,
        phase: RwSignal::new(Phase::Preparation),
        media_etat: RwSignal::new(EtatMedia::default()),
        message: RwSignal::new(None),
        annonce: RwSignal::new(String::new()),
        occupe: RwSignal::new(false),
        camera: RwSignal::new(false),
        micro: RwSignal::new(false),
        tour: StoredValue::new(0),
    };
    // Une horloge d'une seconde : relance de la salle d'attente, lecture de l'état de la liaison.
    let secondes = StoredValue::new(0u32);
    Effect::new(move |_| {
        if let Ok(h) = set_interval_with_handle(
            move || match salle.phase.try_get_untracked() {
                Some(Phase::Attente { .. }) => {
                    secondes.update_value(|s| *s += 1);
                    if secondes.get_value() % RELANCE_ATTENTE_S == 0 {
                        salle.rejoindre(true);
                    }
                }
                Some(Phase::Salle {
                    avec_serveur: true, ..
                }) => {
                    let lu = media::lire();
                    if !lu.is_empty() {
                        let e = EtatMedia::lire(&lu);
                        if salle.media_etat.with_untracked(|a| *a != e) {
                            if salle.media_etat.with_untracked(|a| a.etat != e.etat) {
                                salle.annonce.set(e.phrase().to_string());
                            }
                            salle.media_etat.set(e);
                        }
                    }
                }
                _ => {}
            },
            std::time::Duration::from_secs(1),
        ) {
            on_cleanup(move || h.clear());
        }
    });
    on_cleanup(move || {
        salle.tour.update_value(|t| *t += 1);
        media::quitter();
    });
    // La phase seule choisit l'écran : les changements d'état de la liaison ne le reconstruisent pas.
    let phase = Memo::new(move |_| salle.phase.get());
    view! {
        <Annonce message=salle.annonce/>
        {move || salle.message.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match phase.get() {
            Phase::Preparation => view! { <Preparation salle=salle/> }.into_any(),
            Phase::Attente { hote_absent } => view! { <Attente salle=salle hote_absent=hote_absent/> }.into_any(),
            Phase::Salle { hote, avec_serveur } => view! { <EnSalle salle=salle hote=hote avec_serveur=avec_serveur/> }.into_any(),
            Phase::Sortie => view! { <Sortie salle=salle/> }.into_any(),
        }}
    }
}

#[component]
fn Preparation(salle: Salle) -> impl IntoView {
    let erreur = RwSignal::new(String::new());
    let essaye = RwSignal::new(false);
    // L'essai suit les cases : cocher allume, décocher coupe.
    Effect::new(move |_| {
        let (camera, micro) = (salle.camera.get(), salle.micro.get());
        essaye.set(camera || micro);
        spawn_local(async move {
            let code = media::essayer(camera, micro).await;
            let _ = erreur.try_set(code);
        });
    });
    on_cleanup(media::arreter_essai);
    view! {
        <section class="ra-section" aria-labelledby="visio-essai">
            <h2 id="visio-essai" class="vs-section-titre">"Essayer mon matériel"</h2>
            <p class="texte-attenue">"Le micro et la caméra sont coupés tant que vous ne les cochez pas. L'essai reste sur votre appareil."</p>
            <Case id="visio-camera" libelle="Allumer ma caméra" coche=salle.camera/>
            <Case id="visio-micro" libelle="Ouvrir mon micro" coche=salle.micro/>
            <video id="visio-essai-video" class="visio-video" class:visio-cache=move || !salle.camera.get()
                autoplay=true playsinline=true muted=true aria-label="Aperçu de ma caméra"></video>
            <div class:visio-cache=move || !salle.micro.get()>
                <label for="visio-essai-niveau">"Niveau du micro (parlez)"</label>
                <meter id="visio-essai-niveau" class="visio-niveau" min="0" max="100" value="0"></meter>
            </div>
            {move || erreur_materiel(&erreur.get()).filter(|_| essaye.get()).map(|m| view! {
                <Alerte niveau=Niveau::Avertissement titre=m/>
            })}
            <p class="texte-attenue">"La liaison est chiffrée jusqu'au serveur de l'établissement, pas de bout en bout."</p>
            <Bouton variante=Variante::Primaire en_cours=salle.occupe on_click=Callback::new(move |_| salle.rejoindre(false))>
                "Rejoindre la salle"
            </Bouton>
        </section>
    }
}

#[component]
fn Attente(salle: Salle, hote_absent: bool) -> impl IntoView {
    let titre = if hote_absent {
        "L'enseignant n'est pas encore arrivé"
    } else {
        "Vous êtes dans la salle d'attente"
    };
    view! {
        <section class="ra-section">
            <Alerte niveau=Niveau::Info titre=titre>
                <p>"Restez sur cette page : vous entrerez dès que l'enseignant vous aura admis."</p>
            </Alerte>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=salle.occupe on_click=Callback::new(move |_| salle.rejoindre(false))>
                    "Vérifier maintenant"
                </Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| salle.quitter(Phase::Preparation))>
                    "Quitter la salle d'attente"
                </Bouton>
            </div>
        </section>
    }
}

#[component]
fn EnSalle(salle: Salle, hote: bool, avec_serveur: bool) -> impl IntoView {
    let etat = salle.media_etat;
    let connecte = Memo::new(move |_| etat.with(EtatMedia::connecte));
    let micro_ouvert = Memo::new(move |_| etat.with(|e| e.micro));
    let camera_allumee = Memo::new(move |_| etat.with(|e| e.camera));
    let a_relancer = Memo::new(move |_| {
        !avec_serveur || etat.with(|e| e.etat == "attente_serveur" || e.etat == "perdu")
    });
    let presents = move || {
        let mut l = etat.with(|e| e.participants.clone());
        if l.is_empty() {
            l.push(Present {
                moi: true,
                ..Present::default()
            });
        }
        l
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-salle">
            <h2 id="visio-salle" class="vs-section-titre">"Salle"</h2>
            {move || {
                let e = etat.get();
                let niveau = if e.connecte() { Niveau::Succes } else { Niveau::Info };
                view! { <Alerte niveau=niveau titre=e.phrase()/> }
            }}
            {move || etat.with(|e| erreur_materiel(&e.erreur)).map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
            // Rempli par l'îlot média : Leptos ne touche pas à son contenu.
            <div id="visio-scene" class="visio-scene" role="group" aria-label="Images des participants"></div>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !connecte.get())
                    on_click=Callback::new(move |_| media::micro(!micro_ouvert.get_untracked()))>
                    {move || if micro_ouvert.get() { "Couper mon micro" } else { "Ouvrir mon micro" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !connecte.get())
                    on_click=Callback::new(move |_| media::camera(!camera_allumee.get_untracked()))>
                    {move || if camera_allumee.get() { "Éteindre ma caméra" } else { "Allumer ma caméra" }}
                </Bouton>
                {move || etat.with(|e| e.audio_bloque).then(|| view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| media::ecouter())>
                        "Activer le son"
                    </Bouton>
                })}
                {move || a_relancer.get().then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=salle.occupe on_click=Callback::new(move |_| {
                        media::quitter();
                        salle.rejoindre(false);
                    })>
                        "Réessayer la liaison"
                    </Bouton>
                })}
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| salle.quitter(Phase::Sortie))>
                    "Quitter la salle"
                </Bouton>
            </div>
            <h3>"Participants"</h3>
            <ul class="jvs-liste">
                {move || presents().into_iter().map(|p| view! { <li class="jvs-ligne">{libelle_present(&p)}</li> }).collect_view()}
            </ul>
        </section>
        {hote.then(|| view! { <Admission creneau=salle.creneau/> })}
    }
}

/// L'hôte admet la personne qui a réservé. Le serveur ne dit pas si elle attend : il le dit à l'admission.
#[component]
fn Admission(creneau: Uuid) -> impl IntoView {
    let occupe = RwSignal::new(false);
    let retour = RwSignal::new(None::<(Niveau, String)>);
    let admettre = move |_| {
        occupe.set(true);
        retour.set(None);
        spawn_local(async move {
            let client = session::client();
            let resultat = async {
                let fil = client.fil_creneau_visio(creneau).await?;
                match personne_a_admettre(&fil) {
                    None => Ok(false),
                    Some(p) => client.visio_admettre_rdv(creneau, p).await.map(|()| true),
                }
            }
            .await;
            let message = match resultat {
                Ok(true) => (Niveau::Succes, "La famille est admise.".to_string()),
                Ok(false) => (
                    Niveau::Info,
                    "Personne n'est attendu sur ce créneau.".to_string(),
                ),
                Err(ent_web_api::ApiError::Introuvable(_)) => (
                    Niveau::Info,
                    "Personne n'attend pour le moment. Réessayez quand la famille sera arrivée."
                        .to_string(),
                ),
                Err(e) => (Niveau::Erreur, message_echec(e)),
            };
            let _ = occupe.try_set(false);
            let _ = retour.try_set(Some(message));
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-admission">
            <h2 id="visio-admission" class="vs-section-titre">"Salle d'attente"</h2>
            <p class="texte-attenue">"La famille attend que vous l'admettiez. Seule la personne qui a réservé peut entrer."</p>
            <Bouton variante=Variante::Primaire en_cours=occupe on_click=Callback::new(admettre)>
                "Admettre la famille"
            </Bouton>
            {move || retour.get().map(|(n, m)| view! { <Alerte niveau=n titre=m/> })}
        </section>
    }
}

#[component]
fn Sortie(salle: Salle) -> impl IntoView {
    view! {
        <section class="ra-section">
            <Alerte niveau=Niveau::Info titre="Vous avez quitté la salle">
                <p>"Votre micro et votre caméra sont coupés. La salle reste ouverte pour les autres."</p>
            </Alerte>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| salle.phase.set(Phase::Preparation))>
                    "Revenir dans la salle"
                </Bouton>
            </div>
        </section>
    }
}
