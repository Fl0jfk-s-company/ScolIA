//! Actions métier de la fiche : ajouter un responsable (avec ou sans e-mail), définir
//! les payeurs, ajouter / proposer / valider / retirer un contact d'urgence, suspendre
//! ou rétablir un lien. Chaque écriture : erreurs affichées dans le dialogue, arrêt sur
//! 401 (reconnexion par-dessus la page), rechargement de la fiche après succès.

use crate::composants_metier::personnes_recuperation::{jours_en_clair, JOURS_SEMAINE};
use ent_web_api::{
    ApiError, ContactUrgenceDto, LienEnAttenteEleveDto, ResponsableDto, ResultatLien,
    RubriquesLienDto,
};
use ent_web_ui::{
    use_notifications, Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, Niveau,
    Selection, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    contact_depuis, libelle_demande, message_guichet, nom_personne, phrase_rubriques,
    piece_a_envoyer, preparer_payeurs, preparer_rubriques, trier_demandes, valider_motif,
    SaisiePayeur, SaisieResponsable, CASE_VERIFICATION, PIECES_IDENTITE,
};
use crate::noyau::{reconnexion, session};

/// Message d'échec d'une écriture ; une session perdue ouvre la reconnexion.
fn message_echec(e: ApiError) -> String {
    match e {
        ApiError::NonConnecte => {
            reconnexion::signaler_session_perdue();
            reconnexion::MESSAGE_SESSION_EXPIREE.into()
        }
        autre => autre.message_utilisateur(),
    }
}

#[component]
pub fn DialogueResponsable(
    ouvert: RwSignal<bool>,
    eleve_id: Uuid,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let lien = RwSignal::new(String::new());
    let garde = RwSignal::new(String::new());
    let autorite = RwSignal::new(true);
    let voir_notes = RwSignal::new(true);
    let voir_vs = RwSignal::new(true);
    let justifier = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let saisie = SaisieResponsable {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            email: email.get_untracked(),
            telephone: telephone.get_untracked(),
            lien: lien.get_untracked(),
            garde: garde.get_untracked(),
            autorite: autorite.get_untracked(),
            voir_notes: voir_notes.get_untracked(),
            voir_vs: voir_vs.get_untracked(),
            justifier: justifier.get_untracked(),
        };
        let ajout = match saisie.ajout() {
            Ok(a) => a,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let client = session::client();
            // Une seule commande : la personne et son lien partent (ou échouent) ensemble.
            let r = client.ajouter_responsable(eleve_id, &ajout).await;
            en_cours.set(false);
            match r {
                Ok(r) => {
                    notifications.succes(match r {
                        ResultatLien::Actif(r) => {
                            format!("{} est lié(e) à l'élève.", nom_personne(&r.personne))
                        }
                        ResultatLien::EnAttente(_) => {
                            "Invitation enregistrée : le lien sera actif \
                            quand la personne l'aura confirmé."
                                .to_string()
                        }
                    });
                    for s in [nom, prenom, email, telephone, lien, garde] {
                        s.set(String::new());
                    }
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <Dialogue ouvert=ouvert titre="Ajouter un responsable" id="fiche-responsable">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ChampTexte id="resp-nom" libelle="Nom" valeur=nom requis=true autocomplete="off"/>
                <ChampTexte id="resp-prenom" libelle="Prénom" valeur=prenom autocomplete="off"/>
                <ChampTexte id="resp-lien" libelle="Lien avec l'élève" valeur=lien requis=true aide="Mère, père, tuteur, grand-parent…"/>
                <ChampTexte id="resp-email" libelle="Adresse e-mail" valeur=email genre="email"
                    aide="Facultative : un parent sans e-mail figure sur la fiche, sans compte. Parents séparés : une adresse par parent."/>
                <ChampTexte id="resp-tel" libelle="Téléphone" valeur=telephone genre="tel" inputmode="tel"/>
                <Selection id="resp-garde" libelle="Garde" valeur=garde options=vec![
                    (String::new(), "Non renseignée".into()),
                    ("exclusive".into(), "Exclusive".into()),
                    ("alternee".into(), "Alternée".into()),
                    ("aucune".into(), "Sans garde".into()),
                ]/>
                <fieldset class="pile">
                    <legend>"Autorité et droits"</legend>
                    <Case id="resp-autorite" libelle="Exerce l'autorité parentale" coche=autorite/>
                    <Case id="resp-notes" libelle="Voit les notes" coche=voir_notes/>
                    <Case id="resp-vs" libelle="Voit la vie scolaire" coche=voir_vs/>
                    <Case id="resp-justifier" libelle="Peut justifier les absences" coche=justifier/>
                </fieldset>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Une ligne de la fenêtre des payeurs.
#[derive(Clone)]
struct LignePayeur {
    lien_id: Uuid,
    nom: String,
    part: RwSignal<String>,
    seul: RwSignal<bool>,
    partage: RwSignal<bool>,
    a_un_foyer: bool,
    /// Un autre responsable de l'enfant vit dans le même foyer.
    foyer_partage: bool,
}

#[component]
pub fn DialoguePayeurs(
    ouvert: RwSignal<bool>,
    eleve_id: Uuid,
    responsables: StoredValue<Vec<ResponsableDto>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    // Une saisie par lien, préremplie avec le réglage actuel.
    let saisies: Vec<LignePayeur> = responsables.with_value(|l| {
        l.iter()
            .map(|r| LignePayeur {
                lien_id: r.lien_id,
                nom: nom_personne(&r.personne),
                part: RwSignal::new(
                    r.part_paiement
                        .filter(|_| r.est_payeur)
                        .map(|p| p.to_string())
                        .unwrap_or_default(),
                ),
                seul: RwSignal::new(r.paie_seul),
                partage: RwSignal::new(r.partage_finances),
                a_un_foyer: r.foyer_id.is_some(),
                foyer_partage: r.foyer_id.is_some()
                    && l.iter()
                        .any(|a| a.lien_id != r.lien_id && a.foyer_id == r.foyer_id),
            })
            .collect()
    });
    let valeurs = StoredValue::new(saisies.clone());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let saisies: Vec<SaisiePayeur> = valeurs.with_value(|v| {
            v.iter()
                .map(|s| SaisiePayeur {
                    lien_id: s.lien_id,
                    part: s.part.get_untracked(),
                    seul: s.seul.get_untracked(),
                    partage: s.partage.get_untracked(),
                })
                .collect()
        });
        let demande = match preparer_payeurs(&saisies) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().regler_payeurs(eleve_id, &demande).await;
            en_cours.set(false);
            match r {
                Ok(_) => {
                    notifications.succes("Payeurs enregistrés.");
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <Dialogue ouvert=ouvert titre="Payeurs et parts" id="fiche-payeurs">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                <p>"Ce choix vaut pour cet enfant. Les payeurs d'un même foyer ont une facture commune, que chacun voit. Celui qui paie seul a son propre compte et ses propres factures : personne d'autre ne les voit."</p>
                <p class="texte-attenue">"Indiquez la part de chaque payeur en pourcentage (total 100 %). Laissez vide pour un non-payeur. Les factures déjà émises ne changent pas."</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {saisies.into_iter().map(|s| {
                    let id = s.lien_id;
                    let aide = if s.a_un_foyer { "" } else { "Sans foyer : ne peut pas être payeur." };
                    let (nom, nom_partage, part) = (s.nom.clone(), s.nom.clone(), s.part);
                    let paie = move || part.with(|p| !p.trim().is_empty());
                    view! {
                        <ChampTexte id=format!("part-{id}") libelle=format!("Part de {} (%)", s.nom) valeur=s.part inputmode="numeric" aide=aide.to_string()/>
                        <Show when=move || s.a_un_foyer && paie()>
                            <Case id=format!("seul-{id}") libelle=format!("{nom} paie seul, avec son propre compte") coche=s.seul/>
                        </Show>
                        <Show when=move || s.foyer_partage && !paie()>
                            <Case id=format!("partage-{id}") libelle=format!("{nom_partage} voit les factures de cet enfant payées par le payeur de son foyer, sans payer") coche=s.partage/>
                        </Show>
                    }
                }).collect_view()}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
pub fn DialogueContact(
    ouvert: RwSignal<bool>,
    eleve_id: Uuid,
    proposition: bool,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let relation = RwSignal::new(String::new());
    let recuperer = RwSignal::new(false);
    let jours: [RwSignal<bool>; 7] = std::array::from_fn(|_| RwSignal::new(false));
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let corps = match contact_depuis(
            &nom.get_untracked(),
            &prenom.get_untracked(),
            &telephone.get_untracked(),
            &relation.get_untracked(),
            recuperer.get_untracked(),
            (1_i16..=7)
                .zip(jours)
                .filter(|(_, c)| recuperer.get_untracked() && c.get_untracked())
                .map(|(j, _)| j)
                .collect(),
        ) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().ajouter_contact(eleve_id, &corps).await;
            en_cours.set(false);
            match r {
                Ok(c) => {
                    notifications.succes(if c.statut == "propose" {
                        "Contact proposé : l'établissement le validera."
                    } else {
                        "Contact d'urgence ajouté."
                    });
                    for s in [nom, prenom, telephone, relation] {
                        s.set(String::new());
                    }
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let titre = if proposition {
        "Proposer un contact d'urgence"
    } else {
        "Ajouter un contact d'urgence"
    };
    view! {
        <Dialogue ouvert=ouvert titre=titre id="fiche-contact">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                {proposition.then(|| view! { <p class="texte-attenue">"Votre proposition sera vérifiée par l'établissement avant d'être utilisée."</p> })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ChampTexte id="contact-nom" libelle="Nom" valeur=nom requis=true autocomplete="off"/>
                <ChampTexte id="contact-prenom" libelle="Prénom" valeur=prenom autocomplete="off"/>
                <ChampTexte id="contact-tel" libelle="Téléphone" valeur=telephone genre="tel" inputmode="tel" requis=true/>
                <ChampTexte id="contact-relation" libelle="Relation avec l'élève" valeur=relation requis=true aide="Grand-parent, voisin, assistante maternelle…"/>
                <Case id="contact-recuperer" libelle="Autorisé(e) à récupérer l'élève" coche=recuperer/>
                {move || recuperer.get().then(|| view! {
                    <fieldset class="pile">
                        <legend>"Seulement certains jours (aucun coché : tous les jours)"</legend>
                        {JOURS_SEMAINE.iter().zip(jours).enumerate().map(|(i, (nom, coche))| view! {
                            <Case id=format!("contact-jour-{i}") libelle=*nom coche=coche/>
                        }).collect_view()}
                    </fieldset>
                })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
pub fn ListeContacts(
    contacts: Vec<ContactUrgenceDto>,
    gerer: bool,
    recharger: Callback<()>,
) -> impl IntoView {
    if contacts.is_empty() {
        return view! { <p class="texte-attenue">"Aucun contact d'urgence."</p> }.into_any();
    }
    let notifications = use_notifications();
    let erreur = RwSignal::new(None::<String>);
    let a_retirer = RwSignal::new(None::<(Uuid, String)>);
    let confirmation = RwSignal::new(false);
    Effect::new(move |_| confirmation.set(a_retirer.get().is_some()));
    let valider = move |id: Uuid| {
        spawn_local(async move {
            match session::client().valider_contact(id).await {
                Ok(()) => {
                    notifications.succes("Contact validé.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let retirer = Callback::new(move |_| {
        let Some((id, _)) = a_retirer.get_untracked() else {
            return;
        };
        a_retirer.set(None);
        spawn_local(async move {
            match session::client().retirer_contact(id).await {
                Ok(()) => {
                    notifications.succes("Contact retiré.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <ul class="ui-liste">
            {contacts.into_iter().map(|c| {
                let nom = nom_personne(&c.personne);
                let tel = c.personne.telephone.clone().unwrap_or_default();
                let mut detail = format!("{} · {}", c.relation, tel);
                if c.peut_recuperer {
                    detail.push_str(" · peut récupérer l'élève");
                    if !c.jours_recuperation.is_empty() {
                        detail.push_str(&format!(" seulement {}", jours_en_clair(&c.jours_recuperation)));
                    }
                }
                let propose = c.statut == "propose";
                let (id, pour) = (c.id, nom.clone());
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{nom}</span>
                            <span class="ui-liste__detail">{detail}</span>
                        </div>
                        {propose.then(|| view! { <Badge libelle="Proposé" ton=TonEtat::Avertissement/> })}
                        {(gerer && propose).then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                libelle_accessible=format!("Valider le contact {pour}")
                                on_click=Callback::new(move |_| valider(id))>"Valider"</Bouton>
                        })}
                        {gerer.then(|| {
                            let pour = pour.clone();
                            view! {
                                <Bouton variante=Variante::Discret taille=Taille::Compacte
                                    libelle_accessible=format!("Retirer le contact {pour}")
                                    on_click=Callback::new(move |_| a_retirer.set(Some((id, pour.clone()))))>"Retirer"</Bouton>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <Confirmation
            ouvert=confirmation
            id="fiche-contact-retrait"
            titre="Retirer ce contact ?"
            message="Le contact n'apparaîtra plus sur la fiche de l'élève. La personne reste connue de l'établissement."
            libelle_confirmer="Retirer"
            danger=true
            on_confirmer=retirer
        />
    }
    .into_any()
}

#[component]
pub fn DialogueSuspension(
    lien: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, lien);
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let Some((id, _)) = lien.get_untracked() else {
            return;
        };
        let m = match valider_motif(&motif.get_untracked()) {
            Ok(m) => m,
            Err(e) => return erreur.set(Some(e)),
        };
        let r = Some(reference.get_untracked()).filter(|r| !r.trim().is_empty());
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let res = session::client().suspendre_lien(id, m, r).await;
            en_cours.set(false);
            match res {
                Ok(_) => {
                    notifications
                        .succes("Lien suspendu : les accès de ce responsable sont coupés.");
                    motif.set(String::new());
                    reference.set(String::new());
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <Dialogue ouvert=ouvert titre="Suspendre le lien d'un responsable" id="fiche-suspension">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                <p>{move || lien.get().map(|(_, n)| format!(
                    "{n} n'aura plus accès au dossier, aux notes, à la vie scolaire ni aux messages concernant cet élève, dès la confirmation."
                ))}</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ZoneTexte id="suspension-motif" libelle="Motif (décision de justice…)" valeur=motif requis=true
                    aide="Visible du seul personnel habilité ; jamais transmis aux familles."/>
                <ChampTexte id="suspension-ref" libelle="Référence de la décision" valeur=reference autocomplete="off"/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true en_cours=en_cours>"Suspendre le lien"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Ce qu'un responsable voit de l'espace famille, une case par rubrique (`04_DROITS_DES_PARENTS.md`).
#[component]
pub fn DialogueRubriques(
    lien: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, lien);
    let droits = LocalResource::new(move || {
        let cible = lien.get();
        async move {
            match cible {
                Some((id, _)) => session::client().rubriques_lien(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Ce que ce responsable voit" id="fiche-rubriques">
            {move || match droits.get() {
                None => view! { <p>"Chargement…"</p> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(d))) => {
                    let nom = lien.with_untracked(|l| l.as_ref().map(|(_, n)| n.clone())).unwrap_or_default();
                    view! { <FormulaireRubriques droits=d nom=nom ouvert=ouvert recharger=recharger/> }.into_any()
                }
            }}
        </Dialogue>
    }
}

#[component]
fn FormulaireRubriques(
    droits: RubriquesLienDto,
    nom: String,
    ouvert: RwSignal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let phrase = phrase_rubriques(&droits, &nom);
    let verrouille = droits.verrouille;
    let lien_id = droits.lien_id;
    let cases: Vec<(String, String, RwSignal<bool>)> = droits
        .rubriques
        .iter()
        .map(|r| (r.code.clone(), r.libelle.clone(), RwSignal::new(r.ouverte)))
        .collect();
    let avant = StoredValue::new(droits.rubriques);
    let choix = StoredValue::new(cases.clone());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let voulu: Vec<(String, bool)> = choix.with_value(|c| {
            c.iter()
                .map(|(code, _, s)| (code.clone(), s.get_untracked()))
                .collect()
        });
        let demande =
            match avant.with_value(|a| preparer_rubriques(a, &voulu, &motif.get_untracked())) {
                Ok(d) => d,
                Err(e) => return erreur.set(Some(e)),
            };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let res = session::client()
                .regler_rubriques_lien(lien_id, &demande)
                .await;
            en_cours.set(false);
            match res {
                Ok(_) => {
                    notifications.succes("Accès de ce responsable enregistrés.");
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
            <p>{phrase}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {cases.into_iter().map(|(code, libelle, coche)| view! {
                <Case id=format!("rubrique-{code}") libelle=libelle coche=coche desactive=Signal::derive(move || verrouille)/>
            }).collect_view()}
            <p class="texte-attenue">"Les factures et les échéances suivent le payeur : elles se règlent avec « Définir les payeurs »."</p>
            <Show when=move || !verrouille>
                <ZoneTexte id="rubriques-motif" libelle="Motif" valeur=motif requis=true
                    aide="Visible du seul personnel habilité ; jamais transmis aux familles."/>
            </Show>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                    {if verrouille { "Fermer" } else { "Annuler" }}
                </Bouton>
                <Show when=move || !verrouille>
                    <Bouton soumettre=true en_cours=en_cours>"Enregistrer"</Bouton>
                </Show>
            </div>
        </form>
    }
}

#[component]
pub fn DialogueRetablir(
    lien: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, lien);
    let erreur = RwSignal::new(None::<String>);
    let confirmer = Callback::new(move |_| {
        let Some((id, _)) = lien.get_untracked() else {
            return;
        };
        lien.set(None);
        spawn_local(async move {
            match session::client().retablir_lien(id).await {
                Ok(_) => {
                    notifications.succes("Lien rétabli.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Confirmation
            ouvert=ouvert
            id="fiche-retablir"
            titre="Rétablir ce lien ?"
            message="Le responsable retrouvera immédiatement les accès que lui donnent ses droits sur ce lien."
            libelle_confirmer="Rétablir"
            on_confirmer=confirmer
        />
    }
}

/// Demandes de lien en attente de l'élève (personnel `personnes.gerer`) : confirmation au guichet
/// après vérification d'une pièce d'identité. Seul le type de pièce est transmis.
#[component]
pub fn LiensEnAttente(eleve_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let demandes = LocalResource::new(move || async move {
        session::client().liens_en_attente_eleve(eleve_id).await
    });
    let cible = RwSignal::new(None::<(Uuid, String)>);
    let apres = Callback::new(move |_| {
        demandes.refetch();
        recharger.run(());
    });
    view! {
        {move || match demandes.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let l: Vec<LienEnAttenteEleveDto> = trier_demandes(l);
                view! {
                    <h3 id="fiche-attentes">"Liens en attente de confirmation"</h3>
                    <ul class="ui-liste" aria-labelledby="fiche-attentes">
                        {l.into_iter().map(|d| {
                            let phrase = libelle_demande(&d);
                            let nom = phrase.clone();
                            let (id, acces) = (d.attente_id, format!("Confirmer au guichet : {phrase}"));
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal"><span class="ui-liste__titre">{phrase}</span></div>
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                        libelle_accessible=acces
                                        on_click=Callback::new(move |_| cible.set(Some((id, nom.clone()))))>
                                        "Confirmer au guichet"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
            _ => ().into_any(),
        }}
        <DialogueGuichet cible=cible recharger=apres/>
    }
}

#[component]
fn DialogueGuichet(
    cible: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, cible);
    let piece = RwSignal::new(String::new());
    let verifiee = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let Some((id, nom)) = cible.get_untracked() else {
            return;
        };
        let code = match piece_a_envoyer(&piece.get_untracked(), verifiee.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().confirmer_lien_guichet(id, &code).await;
            en_cours.set(false);
            match r {
                Ok(c) => {
                    notifications.succes(message_guichet(c.lien_id.is_some(), &nom));
                    piece.set(String::new());
                    verifiee.set(false);
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(
        PIECES_IDENTITE
            .iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
    );
    view! {
        <Dialogue ouvert=ouvert titre="Confirmer au guichet" id="fiche-guichet">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                <p>{move || cible.get().map(|(_, n)| format!("Personne : {n}"))}</p>
                <p class="texte-attenue">"Seul le type de pièce est enregistré : ni la copie, ni le numéro."</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Selection id="guichet-piece" libelle="Type de pièce d'identité vue" valeur=piece options=options requis=true/>
                <Case id="guichet-verifiee" libelle=CASE_VERIFICATION coche=verifiee/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Confirmer le lien"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
