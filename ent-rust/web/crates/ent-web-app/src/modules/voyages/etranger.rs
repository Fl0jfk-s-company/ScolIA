//! Sorties à l'étranger : par participant, pièces d'identité « vues », AST préparée (PDF), nationalité pour le dossier
//! préfecture et, pour la direction seule, oppositions ou interdictions de sortie du territoire ; dossier préfecture
//! (liste, PDF, trace de transmission). L'écran n'ajoute aucune règle ; rien n'est envoyé à la préfecture.

use base64::Engine as _;
use ent_types::voyages::{ParticipantDto, SortieDetailDto};
use ent_web_api::{ApiError, DossierPrefectureDto, OppositionDto, PiecesVuesDto};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::achats::{lire_fichier, telecharger};
use super::modele_etranger::{
    composer_nationalite, composer_opposition, composer_piece, consigne_copie, est_levee,
    libelle_piece, ligne_prefecture, nom_et_mime_copie, nom_fichier_ast, phrase_dossier,
    phrase_opposition, phrase_piece, phrase_transmission, pieces_du_participant, types_copies,
    NATURES_TITRE, TYPES_OPPOSITION, TYPES_PIECE,
};
use super::modele_premier_degre::lire_date;
use super::premier_degre::date_du_jour;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Section de la fiche des sorties à l'étranger ; absente si le serveur refuse ou ne connaît pas la ressource.
#[component]
pub fn Etranger(d: SortieDetailDto) -> impl IntoView {
    let id = d.sortie.id;
    let direction = d.acces.valider || d.acces.autoriser;
    let gestion = d.acces.porteur || d.acces.participants || direction;
    (d.sortie.destination == "etranger" && gestion).then(move || {
        let pieces = LocalResource::new(move || async move { session::client().voyage_pieces_vues(id).await });
        let dossier = LocalResource::new(move || async move { session::client().voyage_prefecture(id).await });
        let participants = LocalResource::new(move || async move { session::client().voyage_participants(id).await });
        let ecriture = Ecriture::nouveau(Callback::new(move |_| {
            pieces.refetch();
            dossier.refetch();
        }));
        // Dossiers ouverts : gardés ici pour survivre au rechargement des pièces après une saisie.
        let ouverts = RwSignal::new(Vec::<Uuid>::new());
        view! {
            <section aria-labelledby="voy-etranger">
                <h2 id="voy-etranger" class="vs-section-titre">"Sortie à l'étranger"</h2>
                <RetourEcriture ecriture=ecriture/>
                {move || match (pieces.get(), participants.get()) {
                    (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement du dossier à l'étranger…"/> }.into_any(),
                    (Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))), _) => ().into_any(),
                    (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/> }.into_any(),
                    (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| participants.refetch())/> }.into_any(),
                    (Some(Ok(p)), Some(Ok(liste))) => {
                        let liste: Vec<ParticipantDto> = liste.into_iter().filter(|x| !matches!(x.etat.as_str(), "desiste" | "retire")).collect();
                        view! {
                            <p class="texte-attenue">{consigne_copie(p.copie_autorisee)}</p>
                            {if liste.is_empty() {
                                view! { <p class="texte-attenue">"Aucun élève inscrit."</p> }.into_any()
                            } else {
                                let p = StoredValue::new(p);
                                view! {
                                    <ul class="voy-liste">
                                        {liste.into_iter().map(|x| view! { <DossierParticipant id=id p=x pieces=p direction=direction ecriture=ecriture ouverts=ouverts/> }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                        }.into_any()
                    }
                }}
                {direction.then(|| view! { <Prefecture id=id dossier=dossier ecriture=ecriture/> })}
            </section>
        }
    })
}

#[component]
fn DossierParticipant(
    id: Uuid,
    p: ParticipantDto,
    pieces: StoredValue<PiecesVuesDto>,
    direction: bool,
    ecriture: Ecriture,
    ouverts: RwSignal<Vec<Uuid>>,
) -> impl IntoView {
    let pid = p.id;
    let nom = format!("{} {}", p.prenom, p.nom);
    let ouvert = Signal::derive(move || ouverts.with(|v| v.contains(&pid)));
    let vues: Vec<String> = pieces.with_value(|e| {
        pieces_du_participant(e, pid)
            .into_iter()
            .map(phrase_piece)
            .collect()
    });
    let copies = pieces.with_value(|e| types_copies(e, pid));
    let copie_autorisee = pieces.with_value(|e| e.copie_autorisee);
    let (n1, n2, n3) = (nom.clone(), nom.clone(), nom.clone());
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete"><strong class="voy-carte__titre">{nom}</strong></div>
            {if vues.is_empty() {
                view! { <p class="voy-carte__detail">"Aucune pièce vue pour le moment."</p> }.into_any()
            } else {
                view! { <ul class="voy-liste voy-liste--simple">{vues.into_iter().map(|v| view! { <li class="voy-ligne">{v}</li> }).collect_view()}</ul> }.into_any()
            }}
            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Dossier à l'étranger de {n1}")
                on_click=Callback::new(move |_| ouverts.update(|v| {
                    if let Some(i) = v.iter().position(|x| *x == pid) {
                        v.remove(i);
                    } else {
                        v.push(pid);
                    }
                }))>
                {move || if ouvert.get() { "Fermer le dossier" } else { "Ouvrir le dossier" }}
            </Bouton>
            {move || ouvert.get().then(|| view! {
                <PieceVue id=id pid=pid ecriture=ecriture copie_autorisee=copie_autorisee/>
                <Ast id=id pid=pid nom=n2.clone()/>
                <Nationalite id=id pid=pid ecriture=ecriture/>
                {direction.then(|| copies.iter().map(|t| view! { <CopieIdentite id=id pid=pid type_piece=t.clone() nom=n3.clone()/> }).collect_view())}
                {direction.then(|| view! { <Oppositions id=id pid=pid/> })}
            })}
        </li>
    }
}

/// « Pièce vue » : date de vue et fin de validité si lue. Une copie n'est proposée que si l'établissement a coché le réglage
/// de conservation (le serveur revérifie) ; sans fichier choisi, seule la mention « vue » est enregistrée.
#[component]
fn PieceVue(id: Uuid, pid: Uuid, ecriture: Ecriture, copie_autorisee: bool) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let type_piece = RwSignal::new("cni".to_string());
    let vue = date_du_jour();
    let valable = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let p = format!("voy-pv-{pid}");
    let options: Vec<(String, String)> = TYPES_PIECE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match composer_piece(&type_piece.get_untracked(), &vue.get_untracked(), &valable.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok((t, v, f)) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        let copie = if copie_autorisee {
                            lire_fichier(champ).await.map_err(ApiError::Decodage)?
                        } else {
                            None
                        };
                        let copie = copie.map(|(n, o)| (n, base64::engine::general_purpose::STANDARD.encode(o)));
                        session::client()
                            .voyage_piece_vue_noter(id, pid, &t, v, f, copie.as_ref().map(|(n, b)| (n.as_str(), b.as_str())))
                            .await?;
                        Ok(if copie.is_some() { "Pièce notée comme vue, copie conservée." } else { "Pièce notée comme vue." }.to_string())
                    })
                }
            }
        }>
            <Selection id=format!("{p}-type") libelle="Pièce vue" valeur=type_piece options=options/>
            <ChampTexte id=format!("{p}-vue") libelle="Vue le" valeur=vue genre="date"/>
            <ChampTexte id=format!("{p}-fin") libelle="Valable jusqu'au (si la date est lue)" valeur=valable genre="date"/>
            {copie_autorisee.then(|| view! {
                <label for=format!("{p}-copie")>"Copie de la pièce (facultatif : PDF, JPEG ou PNG)"</label>
                <input id=format!("{p}-copie") node_ref=champ type="file" accept="application/pdf,image/jpeg,image/png"/>
                <p class="texte-attenue">"La copie n'est lisible que par la direction, chaque lecture est tracée, et elle est détruite 31 jours après la fin du séjour."</p>
            })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Noter la pièce comme vue"</Bouton>
        </form>
    }
}

/// Lien de téléchargement de l'AST préparée (PDF à reporter sur le formulaire officiel ; le serveur refuse pour un majeur).
#[component]
fn Ast(id: Uuid, pid: Uuid, nom: String) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let fichier = nom_fichier_ast(&nom);
    let acc = format!("Télécharger l'AST préparée de {nom}");
    view! {
        <div>
            <p class="texte-attenue">"L'AST préparée n'a aucune valeur légale : elle est à reporter sur le formulaire officiel, signé par un titulaire de l'autorité parentale."</p>
            <Bouton variante=Variante::Secondaire libelle_accessible=acc
                on_click=Callback::new(move |_| {
                    let f = fichier.clone();
                    telecharger(f, "application/pdf", erreur, async move { session::client().voyage_ast_preparee(id, pid).await })
                })>"Télécharger l'AST préparée (PDF)"</Bouton>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}

/// Relecture de la copie d'une pièce d'identité conservée : direction seule, chaque lecture est tracée au journal de la sortie.
#[component]
fn CopieIdentite(id: Uuid, pid: Uuid, type_piece: String, nom: String) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let piece = libelle_piece(&type_piece);
    let acc = format!("Relire la copie conservée pour {nom} : {piece}");
    view! {
        <div>
            <p class="texte-attenue">"Chaque lecture de cette copie est enregistrée au journal de la sortie (qui, quand). La copie est détruite 31 jours après la fin du séjour."</p>
            <Bouton variante=Variante::Secondaire libelle_accessible=acc
                on_click=Callback::new(move |_| {
                    let t = type_piece.clone();
                    erreur.set(None);
                    leptos::task::spawn_local(async move {
                        match session::client().voyage_copie_identite(id, pid, &t).await {
                            Ok(o) => {
                                let (nom, mime) = nom_et_mime_copie(&t, &o);
                                if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement(&nom, mime, &o) {
                                    erreur.set(Some(m));
                                }
                            }
                            Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                        }
                    });
                })>{format!("Relire la copie conservée ({piece})")}</Bouton>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}

/// Nationalité et titre de séjour du participant, pour le dossier préfecture.
#[component]
fn Nationalite(id: Uuid, pid: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nationalite = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let numero = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let efface = RwSignal::new(false);
    let p = format!("voy-nat-{pid}");
    let natures: Vec<(String, String)> = NATURES_TITRE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match composer_nationalite(&nationalite.get_untracked(), &nature.get_untracked(), &numero.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok((n, t, num)) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().voyage_prefecture_saisir(id, pid, &n, t.as_deref(), num.as_deref()).await?;
                        Ok("Nationalité enregistrée.".to_string())
                    })
                }
            }
        }>
            <ChampTexte id=format!("{p}-nat") libelle="Nationalité (pays ou adjectif)" valeur=nationalite
                aide="Saisir la nationalité française dispense de la liste."/>
            <Selection id=format!("{p}-nature") libelle="Nature du titre de séjour (si étranger)" valeur=nature options=natures/>
            <ChampTexte id=format!("{p}-num") libelle="Numéro du titre" valeur=numero/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Enregistrer la nationalité"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| efface.set(true))>"Effacer la nationalité saisie…"</Bouton>
            </div>
        </form>
        <Confirmation ouvert=efface id=format!("{p}-efface") titre="Effacer la nationalité saisie"
            message="La nationalité et le titre de séjour saisis pour cet élève sont effacés du dossier de cette sortie."
            libelle_confirmer="Effacer" libelle_annuler="Retour" danger=true
            on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                session::client().voyage_prefecture_effacer(id, pid).await?;
                Ok("Nationalité effacée.".to_string())
            }))/>
    }
}

/// Oppositions : direction seule, chargées à l'ouverture du dossier. Aucun détail judiciaire n'est saisi ni affiché.
#[component]
fn Oppositions(id: Uuid, pid: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().voyage_oppositions(id, pid).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <div>
            <h3 class="vs-section-titre">"Opposition ou interdiction de sortie du territoire"</h3>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des décisions…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) => view! {
                    {if v.is_empty() {
                        view! { <p class="texte-attenue">"Aucune décision enregistrée."</p> }.into_any()
                    } else {
                        view! { <ul class="voy-liste voy-liste--simple">{v.into_iter().map(|o| view! { <LigneOpposition id=id pid=pid o=o ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                    }}
                    <SaisieOpposition id=id pid=pid ecriture=ecriture/>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn LigneOpposition(id: Uuid, pid: Uuid, o: OppositionDto, ecriture: Ecriture) -> impl IntoView {
    let levee = est_levee(&o);
    let pose = o.id;
    let ouvert = RwSignal::new(false);
    view! {
        <li class="voy-ligne">
            <span>{phrase_opposition(&o)}</span>
            {(!levee).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ouvert.set(true))>"Lever…"</Bouton>
            })}
            <Confirmation ouvert=ouvert id=format!("voy-opp-lever-{pose}") titre="Lever l'opposition"
                message="Vous confirmez que la décision est levée. Le blocage des sorties à l'étranger concernées est recalculé pour cet élève ; la levée est tracée."
                libelle_confirmer="Lever la décision" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().voyage_opposition_lever(id, pid, pose).await?;
                    Ok("Décision levée.".to_string())
                }))/>
        </li>
    }
}

#[component]
fn SaisieOpposition(id: Uuid, pid: Uuid, ecriture: Ecriture) -> impl IntoView {
    let type_op = RwSignal::new("OST".to_string());
    let decision = date_du_jour();
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let p = format!("voy-opp-{pid}");
    let options: Vec<(String, String)> = TYPES_OPPOSITION
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match composer_opposition(&type_op.get_untracked(), &decision.get_untracked(), &fin.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok(_) => { erreur.set(None); ouvert.set(true); }
            }
        }>
            <p class="texte-attenue">"Seuls le type, la date de réception de la décision et sa fin éventuelle sont enregistrés : aucun motif ni référence judiciaire."</p>
            <Selection id=format!("{p}-type") libelle="Type de décision" valeur=type_op options=options/>
            <ChampTexte id=format!("{p}-date") libelle="Décision reçue le" valeur=decision genre="date" requis=true/>
            <ChampTexte id=format!("{p}-fin") libelle="Fin de la décision (si connue)" valeur=fin genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton soumettre=true variante=Variante::Danger en_cours=ecriture.en_cours>"Enregistrer la décision…"</Bouton>
        </form>
        <Confirmation ouvert=ouvert id=format!("{p}-confirmer") titre="Enregistrer une décision de sortie du territoire"
            message="L'élève sera bloqué pour toute sortie à l'étranger concernée par la période, sans dérogation possible, jusqu'à la levée. Les organisateurs verront « bloqué » sans en connaître la cause."
            libelle_confirmer="Enregistrer et bloquer" libelle_annuler="Retour" danger=true
            on_confirmer=Callback::new(move |_| {
                let Ok((t, dec, f)) = composer_opposition(&type_op.get_untracked(), &decision.get_untracked(), &fin.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().voyage_opposition_poser(id, pid, &t, dec, f).await?;
                    Ok("Décision enregistrée ; l'élève est bloqué pour les sorties concernées.".to_string())
                })
            })/>
    }
}

/// Dossier préfecture : liste des élèves de pays tiers, PDF collectif, trace « transmis le ».
#[component]
fn Prefecture(
    id: Uuid,
    dossier: LocalResource<Result<DossierPrefectureDto, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        {move || match dossier.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du dossier préfecture…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <ContenuPrefecture id=id d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuPrefecture(id: Uuid, d: DossierPrefectureDto, ecriture: Ecriture) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let jour = date_du_jour();
    let saisie = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let phrase = phrase_dossier(&d);
    let transmission = phrase_transmission(&d);
    view! {
        <div>
            <h3 class="vs-section-titre">"Dossier préfecture (élèves de pays tiers)"</h3>
            <p>{phrase}</p>
            {transmission.map(|t| view! { <p class="voy-note">{t}</p> })}
            {(!d.lignes.is_empty()).then(|| view! {
                <ul class="voy-liste voy-liste--simple">
                    {d.lignes.iter().map(|l| view! { <li class="voy-ligne">{ligne_prefecture(l)}</li> }).collect_view()}
                </ul>
            })}
            <p class="texte-attenue">"Rien n'est envoyé à la préfecture : vous téléchargez la liste et la transmettez vous-même. Le téléchargement est tracé."</p>
            <div class="voy-actions">
                <Bouton variante=Variante::Secondaire
                    on_click=Callback::new(move |_| telecharger(
                        "dossier-prefecture.pdf".to_string(), "application/pdf", erreur,
                        async move { session::client().voyage_prefecture_pdf(id).await },
                    ))>"Télécharger la liste (PDF)"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match lire_date(&jour.get_untracked()) {
                    Err(m) => saisie.set(Some(m)),
                    Ok(_) => { saisie.set(None); ouvert.set(true); }
                }
            }>
                <ChampTexte id="voy-pref-date" libelle="Transmise à la préfecture le" valeur=jour genre="date" requis=true/>
                {move || saisie.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Marquer la liste comme transmise…"</Bouton>
            </form>
            <Confirmation ouvert=ouvert id="voy-pref-confirmer" titre="Marquer la liste comme transmise"
                message="Vous confirmez avoir transmis la liste à la préfecture par vos propres moyens. Ce geste ajoute seulement la trace (date et nombre d'élèves) ; ScolIA n'envoie rien."
                libelle_confirmer="Marquer comme transmise" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| {
                    let Ok(j) = lire_date(&jour.get_untracked()) else { return };
                    ecriture.lancer(async move {
                        session::client().voyage_prefecture_transmettre(id, Some(j)).await?;
                        Ok("Transmission à la préfecture notée.".to_string())
                    })
                })/>
        </div>
    }
}
