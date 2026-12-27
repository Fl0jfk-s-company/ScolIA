//! Honorabilité des accompagnateurs (FIJAIS) : suivi par personne, accord et état civil minimal, liste pour la DSDEN, gestes
//! « liste transmise » et « avis reçu », exemption, dérogation motivée ; réglage « contrôle exigé » (direction). Le résultat du
//! contrôle n'est jamais saisi ni affiché. ScolIA n'envoie rien : la liste est téléchargée et transmise par la direction.

use ent_types::voyages::SortieDetailDto;
use ent_web_api::{AccompagnateurFijaisDto, ApiError, FijaisDto, ListeDsdenDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_fijais::{
    composer_etat_civil, gestes, hors_suivi, libelle_etat, lire_motif, liste_csv,
    message_arret_controle, nom_complet, nom_fichier_liste, phrase_alerte, phrase_derogation,
    phrase_ligne, phrase_reglage, phrase_synthese, Gestes, CONSIGNE_MOTIF, SEXES,
};
use super::modele_premier_degre::{date_fr, lire_date};
use super::premier_degre::date_du_jour;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "avis_recu" | "exempte" => TonEtat::Ok,
        "a_demander" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

/// Section de la fiche : visible à la direction et au porteur si le serveur répond.
#[component]
pub fn Fijais(d: SortieDetailDto) -> impl IntoView {
    let id = d.sortie.id;
    let direction = d.acces.valider;
    let porteur = d.acces.porteur;
    (direction || porteur).then(move || {
        let etat = LocalResource::new(move || async move { session::client().voyage_fijais(id).await });
        let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
        view! {
            {move || match etat.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'honorabilité des accompagnateurs…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(f)) if !f.applicable && f.accompagnateurs.is_empty() => ().into_any(),
                Some(Ok(f)) => view! {
                    <section aria-labelledby="voy-fijais">
                        <h2 id="voy-fijais" class="vs-section-titre">"Honorabilité des accompagnateurs (FIJAIS)"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <ContenuFijais id=id f=f direction=direction ecriture=ecriture/>
                    </section>
                }.into_any(),
            }}
        }
    })
}

#[component]
fn ContenuFijais(id: Uuid, f: FijaisDto, direction: bool, ecriture: Ecriture) -> impl IntoView {
    let alerte = phrase_alerte(&f);
    let derogation = phrase_derogation(&f);
    let synthese = phrase_synthese(&f);
    let peut_deroger = direction && f.applicable && (f.alerte || f.bloque_prete);
    if !f.exige {
        // Contrôle arrêté par l'établissement : ni liste, ni état civil, ni étapes DSDEN (rien à collecter).
        return view! {
            <p>{synthese}</p>
            <p class="texte-attenue">"Aucune collecte n'est demandée tant que le contrôle est arrêté dans les réglages des voyages ; il peut être rétabli à tout moment."</p>
        }
        .into_any();
    }
    view! {
        <p>{synthese}</p>
        {alerte.map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
        {derogation.map(|m| view! { <p class="voy-note">{m}</p> })}
        <p class="texte-attenue">"Le résultat du contrôle n'est jamais enregistré dans ScolIA : seules les dates et les personnes sont suivies."</p>
        {if f.accompagnateurs.is_empty() {
            view! { <p class="texte-attenue">"Aucun accompagnateur à suivre pour le moment."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste">
                    {f.accompagnateurs.into_iter().map(|a| view! { <LigneAccompagnateur id=id a=a direction=direction ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any()
        }}
        {direction.then(|| view! { <GestesGroupes id=id ecriture=ecriture/> })}
        {direction.then(|| view! { <ListeDsden id=id/> })}
        {peut_deroger.then(|| view! { <Derogation id=id ecriture=ecriture/> })}
    }
    .into_any()
}

#[component]
fn LigneAccompagnateur(
    id: Uuid,
    a: AccompagnateurFijaisDto,
    direction: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let pid = a.personne_id;
    let hors = hors_suivi(&a);
    let mut g = gestes(&a.etat);
    if hors {
        // Présumé hors contrôle : pas de geste d'accord ni d'exemption tant qu'il n'est pas ajouté au suivi.
        g = Gestes {
            suivre: true,
            ..Gestes::default()
        };
    }
    let nom = nom_complet(&a);
    let phrase = phrase_ligne(&a);
    let (n1, n2, n3, n4) = (nom.clone(), nom.clone(), nom.clone(), nom.clone());
    let saisie_ouverte = RwSignal::new(false);
    let retrait = RwSignal::new(false);
    let exemption = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let id_confirm_retrait = format!("voy-fijais-retrait-{pid}");
    let id_confirm_exemption = format!("voy-fijais-exemption-{pid}");
    let champ_motif = format!("voy-fijais-motif-{pid}");
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{nom}</strong>
                <Badge libelle=libelle_etat(&a.etat) ton=ton_etat(&a.etat)/>
            </div>
            <p class="voy-carte__detail">{phrase}</p>
            <div class="voy-actions">
                {g.accord.then(|| view! {
                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Saisir l'accord de {n1}")
                        on_click=Callback::new(move |_| saisie_ouverte.update(|o| *o = !*o))>"Accord et état civil"</Bouton>
                })}
                {g.retirer_accord.then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("Retirer l'accord de {n2}")
                        on_click=Callback::new(move |_| retrait.set(true))>"Retirer l'accord…"</Bouton>
                })}
                {(direction && g.exempter).then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("Exempter {n3}")
                        on_click=Callback::new(move |_| {
                            match lire_motif(&motif.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(_) => { erreur.set(None); exemption.set(true); }
                            }
                        })>"Exempter…"</Bouton>
                })}
                {(direction && g.suivre).then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("Rétablir {n4} au suivi")
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().voyage_fijais_suivre(id, pid).await?;
                            Ok("Accompagnateur ajouté au suivi.".to_string())
                        }))>{if hors { "Ajouter au contrôle FIJAIS" } else { "Rétablir au suivi" }}</Bouton>
                })}
            </div>
            {(direction && g.exempter).then(|| view! {
                <ChampTexte id=champ_motif libelle="Motif de l'exemption (personnel de l'Éducation nationale reconnu)" valeur=motif aide=CONSIGNE_MOTIF/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
            {move || saisie_ouverte.get().then(|| view! { <SaisieAccord id=id pid=pid ecriture=ecriture ouvert=saisie_ouverte/> })}
            <Confirmation ouvert=retrait id=id_confirm_retrait titre="Retirer l'accord"
                message="La personne retire son accord : le suivi revient à « accord à recueillir » et l'état civil saisi est effacé."
                libelle_confirmer="Retirer l'accord" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().voyage_fijais_retirer_accord(id, pid).await?;
                    Ok("Accord retiré, état civil effacé.".to_string())
                }))/>
            <Confirmation ouvert=exemption id=id_confirm_exemption titre="Exempter cette personne du contrôle"
                message="Cette personne sort du contrôle FIJAIS pour cette sortie (correction manuelle). Son état civil éventuel est effacé. Ce geste est écrit au journal avec le motif."
                libelle_confirmer="Exempter" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| {
                    let Ok(m) = lire_motif(&motif.get_untracked()) else { return };
                    ecriture.lancer(async move {
                        session::client().voyage_fijais_exempter(id, pid, &m).await?;
                        Ok("Personne exemptée du contrôle.".to_string())
                    })
                })/>
        </li>
    }
}

/// Accord de la personne et état civil minimal, saisis pour la liste de la DSDEN ; jamais relus ensuite à l'écran.
#[component]
fn SaisieAccord(id: Uuid, pid: Uuid, ecriture: Ecriture, ouvert: RwSignal<bool>) -> impl IntoView {
    let accord = date_du_jour();
    let sexe = RwSignal::new("F".to_string());
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let naissance = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let p = format!("voy-fijais-{pid}");
    let options: Vec<(String, String)> = SEXES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let jour = match lire_date(&accord.get_untracked()) {
                Ok(j) => j,
                Err(m) => { erreur.set(Some(m)); return; }
            };
            match composer_etat_civil(
                &sexe.get_untracked(), &nom.get_untracked(), &prenom.get_untracked(),
                &naissance.get_untracked(), &lieu.get_untracked(),
            ) {
                Err(m) => erreur.set(Some(m)),
                Ok(ec) => {
                    erreur.set(None);
                    ouvert.set(false);
                    ecriture.lancer(async move {
                        session::client().voyage_fijais_accord(id, pid, jour, &ec).await?;
                        Ok("Accord enregistré.".to_string())
                    })
                }
            }
        }>
            <p class="texte-attenue">"À saisir avec l'accord de la personne. Ces informations servent uniquement à la liste de la DSDEN et sont effacées dès l'avis reçu."</p>
            <ChampTexte id=format!("{p}-accord") libelle="Accord recueilli le" valeur=accord genre="date" requis=true/>
            <Selection id=format!("{p}-sexe") libelle="Sexe" valeur=sexe options=options requis=true/>
            <ChampTexte id=format!("{p}-nom") libelle="Nom de naissance" valeur=nom requis=true/>
            <ChampTexte id=format!("{p}-prenom") libelle="Premier prénom" valeur=prenom/>
            <ChampTexte id=format!("{p}-naissance") libelle="Date de naissance" valeur=naissance genre="date" requis=true/>
            <ChampTexte id=format!("{p}-lieu") libelle="Lieu de naissance" valeur=lieu requis=true/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'accord"</Bouton>
        </form>
    }
}

/// « Liste transmise » et « avis reçu » : gestes de la direction sur toutes les personnes concernées par l'étape.
#[component]
fn GestesGroupes(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour_transmise = date_du_jour();
    let jour_avis = date_du_jour();
    let erreur = RwSignal::new(None::<String>);
    let transmise = RwSignal::new(false);
    let avis = RwSignal::new(false);
    let verifier =
        move |s: RwSignal<String>, ouvre: RwSignal<bool>| match lire_date(&s.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(_) => {
                erreur.set(None);
                ouvre.set(true);
            }
        };
    view! {
        <div>
            <h3 class="vs-section-titre">"Étapes du contrôle"</h3>
            <ChampTexte id="voy-fijais-d-transmise" libelle="Liste transmise à la DSDEN le" valeur=jour_transmise genre="date"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| verifier(jour_transmise, transmise))>"Liste transmise à la DSDEN…"</Bouton>
            <ChampTexte id="voy-fijais-d-avis" libelle="Avis reçu le" valeur=jour_avis genre="date"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| verifier(jour_avis, avis))>"Avis reçu…"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </div>
        <Confirmation ouvert=transmise id="voy-fijais-c-transmise" titre="Liste transmise à la DSDEN"
            message="Vous confirmez avoir transmis la liste à la DSDEN par vos propres moyens (ScolIA n'envoie rien). Toutes les personnes dont l'accord est recueilli passent à « liste transmise »."
            libelle_confirmer="Liste transmise" libelle_annuler="Retour"
            on_confirmer=Callback::new(move |_| {
                let Ok(j) = lire_date(&jour_transmise.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().voyage_fijais_geste(id, "transmise", j).await?;
                    Ok(format!("Liste notée transmise le {}.", date_fr(j)))
                })
            })/>
        <Confirmation ouvert=avis id="voy-fijais-c-avis" titre="Avis reçu"
            message="Vous confirmez avoir reçu l'avis pour toutes les personnes dont la liste est transmise. Le résultat n'est pas enregistré et l'état civil saisi est effacé définitivement."
            libelle_confirmer="Avis reçu" libelle_annuler="Retour"
            on_confirmer=Callback::new(move |_| {
                let Ok(j) = lire_date(&jour_avis.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().voyage_fijais_geste(id, "avis-recu", j).await?;
                    Ok(format!("Avis noté reçu le {}.", date_fr(j)))
                })
            })/>
    }
}

/// Liste à transmettre : affichée puis téléchargeable ; chaque lecture est tracée côté serveur (nombre de lignes, sans nom).
#[component]
fn ListeDsden(id: Uuid) -> impl IntoView {
    let liste = RwSignal::new(None::<ListeDsdenDto>);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <div>
            <h3 class="vs-section-titre">"Liste pour la DSDEN"</h3>
            <p class="texte-attenue">"Seuls les champs exigés figurent dans la liste. Chaque affichage est tracé dans le journal (nombre de lignes, sans nom)."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let l = session::client().voyage_fijais_liste(id).await?;
                    let n = l.personnes.len();
                    liste.set(Some(l));
                    Ok(format!("Liste affichée : {n} personne(s)."))
                }))>"Afficher la liste"</Bouton>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || liste.get().map(|l| {
                let csv = liste_csv(&l);
                let nom = nom_fichier_liste(&l);
                view! {
                    {if l.personnes.is_empty() {
                        view! { <p class="texte-attenue">"Aucune personne dont l'accord soit recueilli."</p> }.into_any()
                    } else {
                        view! {
                            <div class="tableau-defilant"><table class="vs-table">
                                <caption>{format!("Liste de la sortie {}", l.reference_sortie)}</caption>
                                <thead><tr>
                                    <th scope="col">"Sexe"</th><th scope="col">"Nom de naissance"</th><th scope="col">"Premier prénom"</th>
                                    <th scope="col">"Date de naissance"</th><th scope="col">"Lieu de naissance"</th>
                                </tr></thead>
                                <tbody>
                                    {l.personnes.iter().map(|p| view! {
                                        <tr>
                                            <td>{p.sexe.clone()}</td><td>{p.nom_naissance.clone()}</td>
                                            <td>{p.premier_prenom.clone().unwrap_or_default()}</td>
                                            <td>{date_fr(p.date_naissance)}</td><td>{p.lieu_naissance.clone()}</td>
                                        </tr>
                                    }).collect_view()}
                                </tbody>
                            </table></div>
                            <Bouton variante=Variante::Secondaire
                                on_click=Callback::new(move |_| {
                                    if let Err(m) = enregistrer_telechargement(&nom, "text/csv", csv.as_bytes()) {
                                        erreur.set(Some(m));
                                    }
                                })>"Télécharger la liste (CSV)"</Bouton>
                        }.into_any()
                    }}
                }
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}

/// Décision de la direction d'avancer malgré l'absence d'avis : motif obligatoire, ajout seul, confirmation.
#[component]
fn Derogation(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <h3 class="vs-section-titre">"Dérogation motivée"</h3>
            <p class="texte-attenue">"Avancer malgré l'absence d'avis reçu est une décision de la direction. Elle vaut pour les accompagnateurs présents aujourd'hui (une nouvelle décision est demandée si un autre est ajouté ensuite) et reste au journal."</p>
            <ZoneTexte id="voy-fijais-derogation" libelle="Motif de la dérogation" valeur=motif aide=CONSIGNE_MOTIF/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| match lire_motif(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(_) => { erreur.set(None); ouvert.set(true); }
                })>"Poser une dérogation…"</Bouton>
        </div>
        <Confirmation ouvert=ouvert id="voy-fijais-c-derogation" titre="Poser une dérogation"
            message="Vous décidez de lever le blocage malgré l'absence d'avis reçu pour certains accompagnateurs. Cette décision engage la direction ; elle est écrite au journal avec votre motif et ne pourra plus être effacée."
            libelle_confirmer="Poser la dérogation" libelle_annuler="Retour" danger=true
            on_confirmer=Callback::new(move |_| {
                let Ok(m) = lire_motif(&motif.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().voyage_fijais_deroger(id, &m).await?;
                    Ok("Dérogation enregistrée.".to_string())
                })
            })/>
    }
}

/// Réglage « contrôle FIJAIS exigé » (direction). L'arrêt demande une confirmation qui nomme la conséquence.
#[component]
pub fn ReglageFijais() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().fijais_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    let arret = RwSignal::new(false);
    view! {
        {move || match reglage.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement du réglage FIJAIS…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => {
                let exige = r.exige;
                view! {
                    <section aria-labelledby="voy-fijais-reglage">
                        <h2 id="voy-fijais-reglage" class="vs-section-titre">"Contrôle d'honorabilité (FIJAIS)"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <p>{phrase_reglage(&r)}</p>
                        {if exige {
                            view! {
                                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| arret.set(true))>"Arrêter le contrôle FIJAIS…"</Bouton>
                            }.into_any()
                        } else {
                            view! {
                                <Bouton en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().fijais_regler(true).await?;
                                        Ok("Le contrôle FIJAIS est de nouveau exigé.".to_string())
                                    }))>"Rétablir l'exigence du contrôle"</Bouton>
                            }.into_any()
                        }}
                        <Confirmation ouvert=arret id="voy-fijais-arret" titre="Arrêter le contrôle FIJAIS"
                            message=message_arret_controle()
                            libelle_confirmer="Arrêter le contrôle" libelle_annuler="Conserver le contrôle" danger=true
                            on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().fijais_regler(false).await?;
                                Ok("Le contrôle FIJAIS n'est plus exigé.".to_string())
                            }))/>
                    </section>
                }.into_any()
            }
        }}
    }
}
