//! La salle : essai du matériel, salle d'attente, salle, admission, invitation, sortie. Elle sert à un rendez-vous, un
//! cours, un appel depuis une conversation et à l'invité sans compte ; seule la [`Source`] change.

use ent_web_api::{
    ApiError, EtatSessionVisio, InvitationEnvoyeeVisio, ParticipantSalleVisio,
    PreferencesSalleVisio, SondageSalleVisio,
};
use ent_web_ui::{Alerte, Annonce, Bouton, Case, ChampTexte, Confirmation, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::media;
use super::modele::{
    erreur_materiel, issue, libelle_present, EtatMedia, Issue, Present, Source, ATTEND_LE_SERVEUR,
    RELANCE_ATTENTE_S,
};
use super::outils::{Conversation, Moderation, OutilsDeSalle};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

/// Liste des présents et des personnes en attente : relue toutes les 5 secondes.
const RELECTURE_SALLE_S: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Preparation,
    Attente { hote_absent: bool },
    Salle { hote: bool, avec_serveur: bool },
    Sortie,
}

#[derive(Clone, Copy)]
pub(super) struct Salle {
    source: StoredValue<Source>,
    phase: RwSignal<Phase>,
    media_etat: RwSignal<EtatMedia>,
    message: RwSignal<Option<String>>,
    annonce: RwSignal<String>,
    occupe: RwSignal<bool>,
    camera: RwSignal<bool>,
    micro: RwSignal<bool>,
    /// Session du serveur ; un invité n'en reçoit pas.
    pub(super) session: RwSignal<Option<Uuid>>,
    pub(super) serveur: RwSignal<Vec<ParticipantSalleVisio>>,
    /// Verrous, conversation et sous-groupe, relus avec la liste des présents.
    pub(super) classe: RwSignal<EtatSessionVisio>,
    pub(super) sondage: RwSignal<Option<SondageSalleVisio>>,
    /// Le sous-groupe dont on a rejoint l'image et le son.
    pub(super) dans_groupe: RwSignal<Option<Uuid>>,
    /// Change à chaque sortie : une réponse arrivée après est ignorée.
    tour: StoredValue<u32>,
}

impl Salle {
    /// Conseil de classe ou instance : le président peut faire sortir quelqu'un d'une délibération.
    pub(super) fn deliberation(self) -> bool {
        self.source.with_value(|s| matches!(s, Source::Salle { contexte, .. } if contexte == "conseil" || contexte == "instance"))
    }

    fn client(self) -> ent_web_api::ApiClient {
        if self.source.with_value(Source::invite) {
            session::client_public()
        } else {
            session::client()
        }
    }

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
        let source = self.source.get_value();
        let client = self.client();
        spawn_local(async move {
            let reponse = source.rejoindre(client).await;
            // La page a été quittée entre-temps : ni caméra ni liaison.
            if self.tour.try_get_value() != Some(tour) {
                return;
            }
            self.occupe.set(false);
            if matches!(reponse, Err(ApiError::NonConnecte)) {
                self.message.set(Some(message_echec(ApiError::NonConnecte)));
                return;
            }
            if let Ok(Some(s)) = reponse.as_ref().map(|r| r.session_id) {
                self.session.set(Some(s));
            }
            match issue(&source, reponse) {
                Issue::Attente { hote_absent } => self.aller(
                    Phase::Attente { hote_absent },
                    if hote_absent {
                        "L'hôte n'est pas encore arrivé."
                    } else {
                        "Vous êtes dans la salle d'attente."
                    },
                ),
                Issue::Salle {
                    hote,
                    liaison: Some((url, jeton)),
                } => {
                    self.aller(
                        Phase::Salle {
                            hote,
                            avec_serveur: true,
                        },
                        "Vous êtes dans la salle.",
                    );
                    self.relire();
                    media::connecter(
                        url,
                        jeton,
                        self.micro.try_get_untracked().unwrap_or(false),
                        self.camera.try_get_untracked().unwrap_or(false),
                    )
                    .await;
                }
                Issue::Salle {
                    hote,
                    liaison: None,
                } => {
                    self.media_etat.set(EtatMedia {
                        etat: "attente_serveur".into(),
                        ..EtatMedia::default()
                    });
                    self.aller(
                        Phase::Salle {
                            hote,
                            avec_serveur: false,
                        },
                        ATTEND_LE_SERVEUR,
                    );
                    self.relire();
                }
                Issue::Refus(m) => {
                    self.phase.set(Phase::Preparation);
                    self.message.set(Some(m));
                }
            }
        });
    }

    /// Relit qui est là. Si le serveur ne nous connaît plus dans la salle (fermée, ou sortie décidée), on sort.
    fn relire(self) {
        let Some(s) = self.session.try_get_untracked().flatten() else {
            return;
        };
        let tour = self.tour.get_value();
        spawn_local(async move {
            let reponse = session::client().visio_etat_session(s).await;
            if self.tour.try_get_value() != Some(tour) {
                return;
            }
            match reponse {
                Ok(e) => {
                    if self.serveur.with_untracked(|a| *a != e.participants) {
                        self.serveur.set(e.participants.clone());
                    }
                    let rappele =
                        self.dans_groupe.get_untracked().is_some() && e.sous_groupe_id.is_none();
                    if self.classe.with_untracked(|a| *a != e) {
                        self.classe.set(e);
                    }
                    if rappele {
                        // Le sous-groupe est fini : retour dans la salle.
                        self.dans_groupe.set(None);
                        media::quitter();
                        self.rejoindre(true);
                    }
                }
                // L'hôte nous fait patienter (point individuel d'un conseil) : on attend, l'entrée est redemandée seule.
                Err(ApiError::Conflit(_)) => self.patienter(),
                Err(ApiError::Introuvable(_)) => {
                    self.couper(Phase::Sortie);
                    self.message.set(Some(
                        "La salle a été fermée, ou l'hôte vous en a fait sortir.".into(),
                    ));
                }
                Err(_) => {}
            }
        });
        spawn_local(async move {
            if let Ok(sondage) = session::client().visio_sondage(s).await {
                if self.tour.try_get_value() == Some(tour)
                    && self.sondage.with_untracked(|a| *a != sondage)
                {
                    self.sondage.set(sondage);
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

    /// Remis en salle d'attente par l'hôte : image et son coupés, la page redemande l'entrée d'elle-même.
    fn patienter(self) {
        self.tour.update_value(|t| *t += 1);
        media::quitter();
        self.media_etat.set(EtatMedia::default());
        self.serveur.set(Vec::new());
        self.classe.set(EtatSessionVisio::default());
        self.sondage.set(None);
        self.dans_groupe.set(None);
        self.occupe.set(false);
        self.message.set(None);
        self.aller(
            Phase::Attente { hote_absent: false },
            "L'hôte vous a placé en salle d'attente pour un moment.",
        );
    }

    /// Coupe micro, caméra et liaison sur cet appareil.
    fn couper(self, vers: Phase) {
        self.tour.update_value(|t| *t += 1);
        media::quitter();
        self.media_etat.set(EtatMedia::default());
        self.serveur.set(Vec::new());
        self.classe.set(EtatSessionVisio::default());
        self.sondage.set(None);
        self.dans_groupe.set(None);
        self.occupe.set(false);
        self.message.set(None);
        self.aller(vers, "Vous avez quitté la salle.");
    }

    /// Image et son du sous-groupe : on quitte la salle commune le temps du travail.
    pub(super) fn rejoindre_groupe(self, groupe: Uuid) {
        let Some(s) = self.session.get_untracked() else {
            return;
        };
        let tour = self.tour.get_value();
        spawn_local(async move {
            let reponse = session::client().visio_entrer_sous_groupe(s, groupe).await;
            if self.tour.try_get_value() != Some(tour) {
                return;
            }
            match issue(&self.source.get_value(), reponse) {
                Issue::Salle {
                    liaison: Some((url, jeton)),
                    ..
                } => {
                    self.dans_groupe.set(Some(groupe));
                    media::quitter();
                    media::connecter(
                        url,
                        jeton,
                        self.micro.try_get_untracked().unwrap_or(false),
                        self.camera.try_get_untracked().unwrap_or(false),
                    )
                    .await;
                }
                Issue::Salle { liaison: None, .. } => {
                    self.message.set(Some(ATTEND_LE_SERVEUR.to_string()));
                }
                Issue::Refus(m) => self.message.set(Some(m)),
                Issue::Attente { .. } => {}
            }
        });
    }

    /// Une réunion : sa conversation écrite peut être gardée avec le compte rendu.
    pub(super) fn contexte_reunion(self) -> bool {
        self.source
            .with_value(|s| matches!(s, Source::Salle { contexte, .. } if contexte == "reunion"))
    }

    /// Relit la salle après un geste.
    pub(super) fn actualiser(self) {
        self.relire();
    }

    pub(super) fn signaler_echec(self, e: ApiError) {
        self.message.set(Some(message_echec(e)));
    }

    /// Sortie voulue : le serveur note l'heure.
    fn quitter(self, vers: Phase) {
        if let Some(s) = self.session.get_untracked() {
            spawn_local(async move {
                // Déjà dehors ou salle fermée : rien à signaler.
                let _ = session::client().visio_quitter(s).await;
            });
        }
        self.session.set(None);
        self.couper(vers);
    }

    fn terminer(self) {
        let Some(s) = self.session.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match session::client().visio_terminer(s).await {
                Ok(()) => {
                    self.session.set(None);
                    self.couper(Phase::Sortie);
                }
                Err(e) => self.message.set(Some(message_echec(e))),
            }
        });
    }
}

#[component]
pub fn SalleVisio(source: Source) -> impl IntoView {
    let salle = Salle {
        source: StoredValue::new(source),
        phase: RwSignal::new(Phase::Preparation),
        media_etat: RwSignal::new(EtatMedia::default()),
        message: RwSignal::new(None),
        annonce: RwSignal::new(String::new()),
        occupe: RwSignal::new(false),
        camera: RwSignal::new(false),
        micro: RwSignal::new(false),
        session: RwSignal::new(None),
        serveur: RwSignal::new(Vec::new()),
        classe: RwSignal::new(EtatSessionVisio::default()),
        sondage: RwSignal::new(None),
        dans_groupe: RwSignal::new(None),
        tour: StoredValue::new(0),
    };
    // Une horloge d'une seconde : salle d'attente, état de la liaison, liste des présents.
    let secondes = StoredValue::new(0u32);
    Effect::new(move |_| {
        if let Ok(h) = set_interval_with_handle(
            move || {
                secondes.update_value(|s| *s += 1);
                match salle.phase.try_get_untracked() {
                    Some(Phase::Attente { .. }) => {
                        if secondes.get_value().is_multiple_of(RELANCE_ATTENTE_S) {
                            salle.rejoindre(true);
                        }
                    }
                    Some(Phase::Salle { avec_serveur, .. }) => {
                        if secondes.get_value().is_multiple_of(RELECTURE_SALLE_S) {
                            salle.relire();
                        }
                        let lu = if avec_serveur {
                            media::lire()
                        } else {
                            String::new()
                        };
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
                }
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
    let source = salle.source.get_value();
    let libelle = source.libelle_entree();
    let source_invite = source.invite();
    let code = match source {
        Source::Invite { code, .. } => Some(code),
        _ => None,
    };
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
            {(!source_invite).then(|| view! { <Preferences salle=salle/> })}
            {code.map(|code| view! {
                <ChampTexte id="visio-code" libelle="Code reçu avec le lien" valeur=code autocomplete="one-time-code".to_string()/>
            })}
            <p class="texte-attenue">"La liaison est chiffrée jusqu'au serveur de l'établissement, pas de bout en bout."</p>
            <Bouton variante=Variante::Primaire en_cours=salle.occupe
                desactive=Signal::derive(move || code.is_some_and(|c| c.with(|c| c.trim().is_empty())))
                on_click=Callback::new(move |_| salle.rejoindre(false))>
                {libelle}
            </Bouton>
        </section>
    }
}

/// Mes réglages de salle, gardés d'une visio à l'autre (VIS-236).
#[component]
fn Preferences(salle: Salle) -> impl IntoView {
    let cases: [(&str, &str, RwSignal<bool>); 6] = [
        ("audio-seul", "Participer au son seul", RwSignal::new(false)),
        (
            "camera-coupee",
            "Entrer avec la caméra coupée",
            RwSignal::new(false),
        ),
        ("flou", "Flouter mon arrière-plan", RwSignal::new(false)),
        ("partage", "Agrandir l'écran partagé", RwSignal::new(false)),
        (
            "interprete",
            "Garder l'interprète à l'écran",
            RwSignal::new(false),
        ),
        (
            "raccourcis",
            "Activer les raccourcis clavier",
            RwSignal::new(false),
        ),
    ];
    let retour = RwSignal::new(None::<String>);
    let occupe = RwSignal::new(false);
    spawn_local(async move {
        if let Ok(p) = session::client().visio_preferences().await {
            let valeurs = [
                p.audio_seul,
                p.camera_coupee,
                p.flou_arriere_plan,
                p.agrandir_partage,
                p.epingler_interprete,
                p.raccourcis_clavier,
            ];
            for ((_, _, s), v) in cases.iter().zip(valeurs) {
                let _ = s.try_set(v);
            }
            if p.audio_seul || p.camera_coupee {
                let _ = salle.camera.try_set(false);
            }
        }
    });
    let enregistrer = move |_| {
        let v: Vec<bool> = cases.iter().map(|(_, _, s)| s.get_untracked()).collect();
        let p = PreferencesSalleVisio {
            audio_seul: v[0],
            camera_coupee: v[1],
            flou_arriere_plan: v[2],
            agrandir_partage: v[3],
            epingler_interprete: v[4],
            raccourcis_clavier: v[5],
        };
        occupe.set(true);
        spawn_local(async move {
            let r = session::client().visio_enregistrer_preferences(p).await;
            let _ = retour.try_set(Some(match r {
                Ok(_) => "Préférences enregistrées.".to_string(),
                Err(e) => message_echec(e),
            }));
            let _ = occupe.try_set(false);
        });
    };
    view! {
        <details>
            <summary>"Mes préférences de visio"</summary>
            {cases.into_iter().map(|(id, libelle, coche)| view! { <Case id=format!("visio-pref-{id}") libelle=libelle coche=coche/> }).collect_view()}
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(enregistrer)>"Enregistrer mes préférences"</Bouton>
            {move || retour.get().map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
        </details>
    }
}

#[component]
fn Attente(salle: Salle, hote_absent: bool) -> impl IntoView {
    let titre = if hote_absent {
        "L'hôte n'est pas encore arrivé"
    } else {
        "Vous êtes dans la salle d'attente"
    };
    view! {
        <section class="ra-section">
            <Alerte niveau=Niveau::Info titre=titre>
                <p>"Restez sur cette page : vous entrerez dès que l'hôte vous aura admis."</p>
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

fn libelle_role(p: &ParticipantSalleVisio) -> String {
    let role = match p.role.as_str() {
        "hote" => " (hôte)",
        "cohote" => " (co-hôte)",
        "observateur" => " (observateur)",
        _ => "",
    };
    let invite = if p.invite { ", sans compte" } else { "" };
    format!("{}{role}{invite}", p.nom)
}

#[component]
fn EnSalle(salle: Salle, hote: bool, avec_serveur: bool) -> impl IntoView {
    let etat = salle.media_etat;
    let terminer = RwSignal::new(false);
    let connecte = Memo::new(move |_| etat.with(EtatMedia::connecte));
    let micro_ouvert = Memo::new(move |_| etat.with(|e| e.micro));
    let camera_allumee = Memo::new(move |_| etat.with(|e| e.camera));
    let a_relancer = Memo::new(move |_| {
        !avec_serveur || etat.with(|e| e.etat == "attente_serveur" || e.etat == "perdu")
    });
    // Liaison établie : ce que dit le serveur média ; sinon les présents connus de l'ENT.
    let presents = move || {
        let l = etat.with(|e| e.participants.clone());
        if !l.is_empty() {
            return l.iter().map(libelle_present).collect::<Vec<_>>();
        }
        let l: Vec<_> = salle
            .serveur
            .with(|s| s.iter().filter(|p| p.admis).map(libelle_role).collect());
        if l.is_empty() {
            vec![libelle_present(&Present {
                moi: true,
                ..Present::default()
            })]
        } else {
            l
        }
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
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !connecte.get())
                    on_click=Callback::new(move |_| media::partage(!etat.with_untracked(|e| e.partage)))>
                    {move || if etat.with(|e| e.partage) { "Arrêter de montrer mon écran" } else { "Montrer mon écran" }}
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
                {(hote && salle.session.get_untracked().is_some()).then(|| view! {
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| terminer.set(true))>
                        "Terminer pour tous"
                    </Bouton>
                })}
            </div>
            <h3>"Participants"</h3>
            <ul class="jvs-liste">
                {move || presents().into_iter().map(|p| view! { <li class="jvs-ligne">{p}</li> }).collect_view()}
            </ul>
        </section>
        {move || salle.session.get().is_some().then(|| view! {
            <OutilsDeSalle salle=salle/>
            <Conversation salle=salle/>
            <Moderation salle=salle/>
        })}
        {hote.then(|| view! {
            <Admission salle=salle/>
            <Invitations salle=salle/>
        })}
        <Confirmation
            ouvert=terminer
            id="visio-terminer"
            titre="Terminer la séance pour tout le monde ?"
            message="Chacun sort de la salle. Rien n'est enregistré, la conversation écrite est effacée."
            libelle_confirmer="Terminer pour tous"
            on_confirmer=Callback::new(move |_| salle.terminer())
        />
    }
}

/// L'hôte admet ou refuse, nom par nom, les personnes en attente.
#[component]
fn Admission(salle: Salle) -> impl IntoView {
    let occupe = RwSignal::new(false);
    let retour = RwSignal::new(None::<String>);
    let decider = move |personne: Uuid, admettre: bool| {
        let Some(s) = salle.session.get_untracked() else {
            return;
        };
        occupe.set(true);
        retour.set(None);
        spawn_local(async move {
            let r = session::client()
                .visio_admission(s, personne, admettre)
                .await;
            let _ = occupe.try_set(false);
            if let Err(e) = r {
                let _ = retour.try_set(Some(message_echec(e)));
            }
            salle.relire();
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-admission">
            <h2 id="visio-admission" class="vs-section-titre">"Salle d'attente"</h2>
            {move || {
                let attente: Vec<_> = salle.serveur.with(|s| s.iter().filter(|p| !p.admis).cloned().collect());
                if attente.is_empty() {
                    view! { <p class="texte-attenue">"Personne n'attend pour le moment."</p> }.into_any()
                } else {
                    view! {
                        <ul class="jvs-liste">
                            {attente.into_iter().map(|p| {
                                let id = p.personne_id;
                                view! {
                                    <li class="jvs-ligne">
                                        <span>{libelle_role(&p)}</span>
                                        <span class="ra-actions">
                                            <Bouton variante=Variante::Primaire en_cours=occupe on_click=Callback::new(move |_| decider(id, true))>"Admettre"</Bouton>
                                            <Bouton variante=Variante::Discret en_cours=occupe on_click=Callback::new(move |_| decider(id, false))>"Refuser"</Bouton>
                                        </span>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </section>
    }
}

/// Inviter par son adresse une personne sans compte : le lien et le code partent à elle seule.
#[component]
fn Invitations(salle: Salle) -> impl IntoView {
    let cible = salle
        .source
        .with_value(|s| s.invitable().map(|(c, id)| (c.to_string(), id)));
    let Some((contexte, id)) = cible else {
        return ().into_any();
    };
    let droits = use_droits_moteur();
    let contexte = StoredValue::new(contexte);
    let nom = RwSignal::new(String::new());
    let adresse = RwSignal::new(String::new());
    let interprete = RwSignal::new(false);
    let occupe = RwSignal::new(false);
    let envoyees = RwSignal::new(Vec::<(String, InvitationEnvoyeeVisio)>::new());
    let retour = RwSignal::new(None::<String>);
    let inviter = Callback::new(move |_| {
        let (n, a) = (
            nom.get_untracked().trim().to_string(),
            adresse.get_untracked().trim().to_string(),
        );
        occupe.set(true);
        retour.set(None);
        spawn_local(async move {
            let r = session::client()
                .visio_inviter(
                    &contexte.get_value(),
                    id,
                    &n,
                    &a,
                    interprete.get_untracked(),
                )
                .await;
            let _ = occupe.try_set(false);
            match r {
                Ok(i) => {
                    let _ = envoyees.try_update(|l| l.push((n, i)));
                    let _ = nom.try_set(String::new());
                    let _ = adresse.try_set(String::new());
                }
                Err(e) => {
                    let _ = retour.try_set(Some(message_echec(e)));
                }
            }
        });
    });
    let revoquer = move |invitation: Uuid| {
        retour.set(None);
        spawn_local(async move {
            match session::client()
                .visio_revoquer_invitation(invitation)
                .await
            {
                Ok(()) => {
                    let _ = envoyees.try_update(|l| l.retain(|(_, i)| i.id != invitation));
                }
                Err(e) => {
                    let _ = retour.try_set(Some(message_echec(e)));
                }
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="visio-inviter">
            <h2 id="visio-inviter" class="vs-section-titre">"Inviter une personne sans compte"</h2>
            {move || if droits.get().a("visio.inviter_externe") {
                view! {
                    <p class="texte-attenue">"Elle reçoit par courriel un lien à son nom et un code, puis attend que vous l'admettiez."</p>
                    <ChampTexte id="visio-invite-nom" libelle="Nom affiché" valeur=nom/>
                    <ChampTexte id="visio-invite-adresse" libelle="Adresse électronique" genre="email" valeur=adresse/>
                    <Case id="visio-invite-interprete" libelle="C'est un interprète" coche=interprete/>
                    <Bouton variante=Variante::Secondaire en_cours=occupe
                        desactive=Signal::derive(move || nom.with(|n| n.trim().is_empty()) || adresse.with(|a| a.trim().is_empty()))
                        on_click=inviter>
                        "Envoyer l'invitation"
                    </Bouton>
                }.into_any()
            } else {
                view! { <p class="texte-attenue">"L'invitation d'une personne extérieure est réservée à la direction et au secrétariat."</p> }.into_any()
            }}
            {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ul class="jvs-liste">
                {move || envoyees.get().into_iter().map(|(n, i)| {
                    let invitation = i.id;
                    let suite = if i.envoye { "invitation envoyée à" } else { "envoi en échec vers" };
                    view! {
                        <li class="jvs-ligne">
                            <span>{format!("{n} : {suite} {}", i.destinataire)}</span>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| revoquer(invitation))>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
    .into_any()
}

#[component]
fn Sortie(salle: Salle) -> impl IntoView {
    view! {
        <section class="ra-section">
            <Alerte niveau=Niveau::Info titre="Vous n'êtes plus dans la salle">
                <p>"Votre micro et votre caméra sont coupés."</p>
            </Alerte>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    salle.message.set(None);
                    salle.phase.set(Phase::Preparation);
                })>
                    "Revenir dans la salle"
                </Bouton>
            </div>
        </section>
    }
}
