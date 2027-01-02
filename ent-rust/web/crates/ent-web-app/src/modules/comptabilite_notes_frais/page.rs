//! Écran des notes de frais (CG6b) : mes notes, saisie, file du valideur, du comptable et du règlement, totaux par personne.

use ent_types::comptabilite_notes_frais::{
    BaremeKmDto, LigneNoteFraisBody, NoteFraisDetailDto, NoteFraisDto, NoteFraisParametreDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, ouvrir_adresse, Lecture};
use crate::modules::comptabilite_achats::ActionMotif;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageNotesFrais() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisie = RwSignal::new(None::<Uuid>);
    let mes =
        LocalResource::new(|| async { session::client().cg_notes_frais(Some("mes"), None).await });
    let a_valider = LocalResource::new(|| async {
        session::client()
            .cg_notes_frais(Some("a_valider"), None)
            .await
    });
    let a_comptabiliser = LocalResource::new(|| async {
        session::client()
            .cg_notes_frais(Some("a_comptabiliser"), None)
            .await
    });
    let a_regler = LocalResource::new(|| async {
        session::client()
            .cg_notes_frais(Some("a_regler"), None)
            .await
    });
    let totaux = LocalResource::new(|| async { session::client().cg_notes_frais_totaux().await });
    let bareme =
        LocalResource::new(|| async { session::client().cg_notes_frais_bareme(None).await });
    let parametres =
        LocalResource::new(|| async { session::client().cg_notes_frais_parametres().await });
    let detail = LocalResource::new(move || {
        let id = choisie.get();
        async move {
            match id {
                Some(id) => session::client().cg_note_frais(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        mes.refetch();
        a_valider.refetch();
        a_comptabiliser.refetch();
        a_regler.refetch();
        totaux.refetch();
        detail.refetch();
        parametres.refetch();
        bareme.refetch();
    }));
    let droits = move || {
        let m = moteur.get();
        DroitsNotes {
            valideur: m.a("achats.valider"),
            direction: m.a("budget.voter"),
            comptable: m.a("comptabilite.saisir") || m.a("comptabilite.valider"),
            regleur: m.a("paiements_fournisseurs.valider"),
        }
    };
    view! {
        <Title text="Notes de frais"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Notes de frais".to_string()
            sous_titre="Vos dépenses avancées et vos trajets au barème kilométrique. Chaque dépense porte son justificatif ; personne ne valide, ne comptabilise ni ne rembourse sa propre note.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().a("achats.demander").then(|| view! {
            <section aria-labelledby="nf-mes">
                <h2 id="nf-mes" class="vs-section-titre">"Mes notes de frais"</h2>
                <ListeNotes ressource=mes choisie=choisie vide="Vous n'avez aucune note de frais."/>
            </section>
            <NouvelleNote ecriture=ecriture/>
        })}
        {move || (droits().valideur || droits().direction).then(|| view! {
            <section aria-labelledby="nf-valider">
                <h2 id="nf-valider" class="vs-section-titre">"À valider"</h2>
                <ListeNotes ressource=a_valider choisie=choisie vide="Aucune note n'attend votre validation."/>
            </section>
        })}
        {move || droits().comptable.then(|| view! {
            <section aria-labelledby="nf-compta">
                <h2 id="nf-compta" class="vs-section-titre">"À comptabiliser"</h2>
                <ListeNotes ressource=a_comptabiliser choisie=choisie vide="Aucune note validée n'attend sa comptabilisation."/>
            </section>
        })}
        {move || droits().regleur.then(|| view! {
            <section aria-labelledby="nf-regler">
                <h2 id="nf-regler" class="vs-section-titre">"À rembourser"</h2>
                <ListeNotes ressource=a_regler choisie=choisie vide="Aucune note comptabilisée n'attend son remboursement."/>
            </section>
        })}
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la note…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => {
                let a_moi = matches!(mes.get(), Some(Ok(l)) if l.iter().any(|n| n.id == d.note.id));
                view! { <DetailNote detail=d a_moi=a_moi droits=droits() ecriture=ecriture/> }.into_any()
            }
        }}
        <section aria-labelledby="nf-totaux">
            <h2 id="nf-totaux" class="vs-section-titre">"Totaux par personne"</h2>
            {move || match totaux.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des totaux…"/> }.into_any(),
                // Sans droit de lecture des totaux, la section reste muette plutôt que d'alarmer.
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| totaux.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune note de frais soumise."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <p class="texte-attenue">"La direction voit des totaux, jamais le détail des notes."</p>
                    <ul class="voy-liste voy-liste--simple">
                        {l.iter().map(|t| view! { <li class="voy-ligne">{phrase_total_agent(t)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section aria-labelledby="nf-bareme">
            <h2 id="nf-bareme" class="vs-section-titre">"Barème kilométrique de l'année"</h2>
            {move || match bareme.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du barème…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bareme.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|b| view! {
                            <li class="voy-ligne">
                                <span>{phrase_bareme(&b)}</span>
                                {move || moteur.get().a("comptabilite.parametrer")
                                    .then(|| view! { <ModifierTranche tranche=b.clone() ecriture=ecriture/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section aria-labelledby="nf-reglages">
            <h2 id="nf-reglages" class="vs-section-titre">"Réglages des notes de frais"</h2>
            {move || match parametres.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parametres.refetch())/> }.into_any(),
                Some(Ok(p)) => view! {
                    <p>{format!("La direction valide aussi une note au-delà de {}. Une dépense au-delà de {} demande un motif. Une dépense de plus de {} jours ne se soumet plus.",
                        euros(p.plafond_note_centimes), euros(p.plafond_ligne_centimes), p.anciennete_max_jours)}</p>
                    {move || moteur.get().a("comptabilite.parametrer")
                        .then(|| view! { <ModifierReglages actuels=p.clone() ecriture=ecriture/> })}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeNotes(
    ressource: LocalResource<Result<Vec<NoteFraisDto>, ent_web_api::ApiError>>,
    choisie: RwSignal<Option<Uuid>>,
    #[prop(into)] vide: String,
) -> impl IntoView {
    view! {
        {move || match ressource.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des notes…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à afficher" message=vide.clone()/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|n| {
                        let (id, texte, etat, ton) = (n.id, phrase_note(&n), libelle_etat_note(&n.etat), ton_note(&n.etat));
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                <Badge libelle=etat ton=ton/>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Une ligne en cours de saisie : un signal par champ, clé croissante.
#[derive(Clone, Copy)]
struct LigneSaisie {
    cle: u32,
    nature: RwSignal<String>,
    date: RwSignal<String>,
    libelle: RwSignal<String>,
    montant: RwSignal<String>,
    tva: RwSignal<String>,
    trajet: RwSignal<String>,
    distance: RwSignal<String>,
    cv: RwSignal<String>,
    /// Identifiant de l'objet rendu par le serveur après le dépôt (jamais saisi à la main).
    justificatif: RwSignal<String>,
    /// Nom du fichier déposé, pour l'affichage.
    justificatif_nom: RwSignal<String>,
    justificatif_erreur: RwSignal<Option<String>>,
    justificatif_en_cours: RwSignal<bool>,
    champ: NodeRef<leptos::html::Input>,
}

impl LigneSaisie {
    fn nouvelle(cle: u32) -> Self {
        Self {
            cle,
            nature: RwSignal::new("repas".to_string()),
            date: RwSignal::new(String::new()),
            libelle: RwSignal::new(String::new()),
            montant: RwSignal::new(String::new()),
            tva: RwSignal::new("0".to_string()),
            trajet: RwSignal::new(String::new()),
            distance: RwSignal::new(String::new()),
            cv: RwSignal::new(String::new()),
            justificatif: RwSignal::new(String::new()),
            justificatif_nom: RwSignal::new(String::new()),
            justificatif_erreur: RwSignal::new(None),
            justificatif_en_cours: RwSignal::new(false),
            champ: NodeRef::new(),
        }
    }
    /// Lit le fichier choisi puis le dépose ; le serveur contrôle le type, l'antivirus et désarme le fichier.
    fn deposer(self) {
        let Some(input) = self.champ.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => {}
                Lecture::Refuse(m) => {
                    input.set_value("");
                    self.justificatif_erreur.set(Some(m));
                }
                Lecture::Fichier(f) => {
                    self.justificatif_erreur.set(None);
                    self.justificatif_en_cours.set(true);
                    match session::client()
                        .cg_deposer_justificatif(&f.nom, &f.octets)
                        .await
                    {
                        Ok(j) => {
                            self.justificatif.set(j.objet_id.to_string());
                            self.justificatif_nom.set(j.nom);
                        }
                        Err(e) => {
                            input.set_value("");
                            self.justificatif.set(String::new());
                            self.justificatif_nom.set(String::new());
                            self.justificatif_erreur.set(Some(e.to_string()));
                        }
                    }
                    self.justificatif_en_cours.set(false);
                }
            }
        });
    }
    fn retirer(self) {
        self.justificatif.set(String::new());
        self.justificatif_nom.set(String::new());
        self.justificatif_erreur.set(None);
        if let Some(input) = self.champ.get_untracked() {
            input.set_value("");
        }
    }
    fn composer(&self) -> Result<LigneNoteFraisBody, String> {
        composer_ligne(
            &self.nature.get_untracked(),
            &self.date.get_untracked(),
            &self.libelle.get_untracked(),
            &self.montant.get_untracked(),
            &self.tva.get_untracked(),
            &self.trajet.get_untracked(),
            &self.distance.get_untracked(),
            &self.cv.get_untracked(),
            &self.justificatif.get_untracked(),
        )
    }
}

#[component]
fn NouvelleNote(ecriture: Ecriture) -> impl IntoView {
    let objet = RwSignal::new(String::new());
    let lignes = RwSignal::new(vec![LigneSaisie::nouvelle(0)]);
    let prochaine = RwSignal::new(1u32);
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section aria-labelledby="nf-nouvelle">
            <h2 id="nf-nouvelle" class="vs-section-titre">"Nouvelle note de frais"</h2>
            <p class="texte-attenue">"La note reste en brouillon jusqu'à sa soumission. Pour les trajets, indiquez la distance et la puissance fiscale : l'indemnité est calculée au barème, en tenant compte des kilomètres déjà indemnisés cette année."</p>
            <ChampTexte id="nf-objet" libelle="Objet de la note" valeur=objet requis=true/>
            <For each=move || lignes.get() key=|l| l.cle let:l>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{format!("Ligne {}", l.cle + 1)}</legend>
                    <Selection id=format!("nf-l-nat-{}", l.cle) libelle="Nature" valeur=l.nature options=options.clone()/>
                    <ChampTexte id=format!("nf-l-date-{}", l.cle) libelle="Date de la dépense" valeur=l.date genre="date"/>
                    <ChampTexte id=format!("nf-l-lib-{}", l.cle) libelle="Libellé" valeur=l.libelle/>
                    {move || if l.nature.get() == "kilometrique" {
                        view! {
                            <ChampTexte id=format!("nf-l-trajet-{}", l.cle) libelle="Trajet (départ, arrivée, motif)" valeur=l.trajet/>
                            <ChampTexte id=format!("nf-l-km-{}", l.cle) libelle="Distance (km)" valeur=l.distance inputmode="numeric"/>
                            <ChampTexte id=format!("nf-l-cv-{}", l.cle) libelle="Puissance fiscale (CV)" valeur=l.cv inputmode="numeric"/>
                        }.into_any()
                    } else {
                        view! {
                            <ChampTexte id=format!("nf-l-mnt-{}", l.cle) libelle="Montant TTC avancé (€)" valeur=l.montant inputmode="decimal"/>
                            <ChampTexte id=format!("nf-l-tva-{}", l.cle) libelle="Dont TVA (%)" valeur=l.tva inputmode="decimal"/>
                            <div class="ui-champ">
                                <label class="ui-champ__libelle" for=format!("nf-l-just-{}", l.cle)>"Justificatif (photo du ticket ou PDF)"</label>
                                <input id=format!("nf-l-just-{}", l.cle) type="file" accept="application/pdf,image/png,image/jpeg,image/webp"
                                    node_ref=l.champ on:change=move |_| l.deposer()/>
                                <p class="texte-attenue">"Obligatoire pour soumettre. Le fichier est analysé par l'antivirus à son dépôt ; la position GPS d'une photo est retirée."</p>
                                {move || l.justificatif_en_cours.get().then(|| view! { <p role="status">"Dépôt du justificatif…"</p> })}
                                {move || (!l.justificatif.get().is_empty()).then(|| view! {
                                    <p role="status">{format!("Justificatif joint : {}", l.justificatif_nom.get())}</p>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| l.retirer())>"Retirer le justificatif"</Bouton>
                                })}
                                {move || l.justificatif_erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                            </div>
                        }.into_any()
                    }}
                </fieldset>
            </For>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let k = prochaine.get_untracked();
                prochaine.set(k + 1);
                lignes.update(|v| v.push(LigneSaisie::nouvelle(k)));
            })>"Ajouter une ligne"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let mut composees = Vec::new();
                for l in lignes.get_untracked() {
                    match l.composer() {
                        Ok(c) => composees.push(c),
                        Err(m) => { erreur.set(Some(format!("Ligne {} : {m}", l.cle + 1))); return; }
                    }
                }
                match composer_note(&objet.get_untracked(), composees) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_creer_note_frais(&b).await?;
                            objet.set(String::new());
                            Ok(format!("Note {} enregistrée en brouillon.", d.note.numero))
                        })
                    }
                }
            })>"Enregistrer le brouillon"</Bouton>
        </section>
    }
}

#[component]
fn DetailNote(
    detail: NoteFraisDetailDto,
    a_moi: bool,
    droits: DroitsNotes,
    ecriture: Ecriture,
) -> impl IntoView {
    let n = detail.note.clone();
    let id = n.id;
    let actions = actions_note(&n, a_moi, droits);
    view! {
        <section aria-labelledby="nf-detail">
            <h2 id="nf-detail" class="vs-section-titre">{format!("Note {}", n.numero)}</h2>
            <p>{phrase_note(&n)}</p>
            {n.tiers_numero.clone().map(|t| view! { <p class="texte-attenue">{format!("Tiers « personnel » : {t}")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|l| {
                    let ligne = l.id;
                    let joint = l.justificatif_objet_id.is_some();
                    let joindre = peut_joindre_piece(&n, a_moi, l);
                    let toutes = detail.lignes.clone();
                    view! {
                        <li class="voy-ligne">
                            {phrase_ligne(l)}
                            {joint.then(|| view! {
                                " "
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        let lien = session::client().cg_lien_justificatif(id, ligne).await?;
                                        ouvrir_adresse(&session::client().adresse_signee(&lien.url)).map_err(ApiError::Invalide)?;
                                        Ok("Justificatif ouvert : le lien expire dans quelques minutes.".to_string())
                                    });
                                })>"Voir le justificatif"</Bouton>
                            })}
                            {joindre.then(|| view! { <JoindrePiece id=id ligne=ligne lignes=toutes ecriture=ecriture/> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {detail.alertes.iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a.clone()/> }).collect_view()}
            {detail.reglement.as_ref().map(|r| view! {
                <p>{format!("Remboursée le {} par {}{} : {}.", r.date_reglement.format("%d/%m/%Y"),
                    if r.moyen == "cheque" { "chèque" } else { "virement" },
                    r.reference.as_deref().map(|x| format!(" (référence {x})")).unwrap_or_default(), euros(r.montant_centimes))}</p>
            })}
            <h3>"Historique"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.decisions.iter().map(|d| view! {
                    <li class="voy-ligne">{format!("{} le {} : {}{}", d.etape, d.le.format("%d/%m/%Y %H:%M"), d.decision,
                        d.motif.as_deref().map(|m| format!(" — {m}")).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
            <div class="voy-ligne">
                {actions.into_iter().map(|a| view! { <ActionNote id=id action=a ecriture=ecriture/> }).collect_view()}
            </div>
        </section>
    }
}

/// Ajoute la pièce d'une dépense d'une note déjà enregistrée (brouillon ou « à compléter ») : dépôt du fichier, puis la note est
/// enregistrée à nouveau avec ses lignes inchangées et le justificatif posé sur celle-ci.
#[component]
fn JoindrePiece(
    id: Uuid,
    ligne: Uuid,
    lignes: Vec<ent_types::comptabilite_notes_frais::LigneNoteFraisDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = move || {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        let lignes = lignes.clone();
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => {}
                Lecture::Refuse(m) => {
                    input.set_value("");
                    erreur.set(Some(m));
                }
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    en_cours.set(true);
                    match session::client()
                        .cg_deposer_justificatif(&f.nom, &f.octets)
                        .await
                    {
                        Ok(j) => {
                            let corps =
                                ent_types::comptabilite_notes_frais::ModifierNoteFraisBody {
                                    objet: None,
                                    lignes: Some(lignes_avec_justificatif(
                                        &lignes, ligne, j.objet_id,
                                    )),
                                };
                            ecriture.lancer(async move {
                                session::client().cg_modifier_note_frais(id, &corps).await?;
                                Ok("Justificatif joint à la dépense.".to_string())
                            });
                        }
                        Err(e) => {
                            input.set_value("");
                            erreur.set(Some(e.to_string()));
                        }
                    }
                    en_cours.set(false);
                }
            }
        });
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=format!("nf-piece-{ligne}")>"Joindre le justificatif (photo du ticket ou PDF)"</label>
            <input id=format!("nf-piece-{ligne}") type="file" accept="application/pdf,image/png,image/jpeg,image/webp"
                node_ref=champ on:change=move |_| envoyer()/>
            {move || en_cours.get().then(|| view! { <p role="status">"Dépôt du justificatif…"</p> })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </div>
    }
}

#[component]
fn ActionNote(id: Uuid, action: &'static str, ecriture: Ecriture) -> impl IntoView {
    let libelle = libelle_action(action);
    let message = confirmation_action(action).to_string();
    if motif_requis(action) {
        view! {
            <ActionMotif id=format!("nf-{action}-{id}") libelle_bouton=libelle libelle_motif="Motif" ecriture=ecriture
                action=Callback::new(move |m: String| {
                    let message = message.clone();
                    ecriture.lancer(async move {
                        session::client().cg_decider_note_frais(id, action, Some(m)).await?;
                        Ok(message)
                    })
                })/>
        }.into_any()
    } else if action == "soumettre" {
        let derogation = RwSignal::new(String::new());
        view! {
            <details>
                <summary>{libelle}</summary>
                <ChampTexte id=format!("nf-derog-{id}") libelle="Motif de dérogation si une ligne dépasse le plafond (facultatif)" valeur=derogation/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = Some(derogation.get_untracked().trim().chars().take(300).collect::<String>()).filter(|m| !m.is_empty());
                    ecriture.lancer(async move {
                        session::client().cg_soumettre_note_frais(id, m).await?;
                        Ok("Note soumise à validation.".to_string())
                    })
                })>"Soumettre à validation"</Bouton>
            </details>
        }.into_any()
    } else if action == "regler" {
        let moyen = RwSignal::new("virement".to_string());
        let reference = RwSignal::new(String::new());
        view! {
            <details>
                <summary>{libelle}</summary>
                <Selection id=format!("nf-moyen-{id}") libelle="Moyen de remboursement" valeur=moyen
                    options=vec![("virement".to_string(), "Virement".to_string()), ("cheque".to_string(), "Chèque".to_string())]/>
                <ChampTexte id=format!("nf-ref-{id}") libelle="Référence (facultatif)" valeur=reference/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let b = ent_types::comptabilite_notes_frais::ReglerNoteFraisBody {
                        moyen: moyen.get_untracked(),
                        reference: Some(reference.get_untracked().trim().to_string()).filter(|r| !r.is_empty()),
                    };
                    ecriture.lancer(async move {
                        session::client().cg_regler_note_frais(id, &b).await?;
                        Ok("Remboursement constaté.".to_string())
                    })
                })>"Constater le remboursement"</Bouton>
            </details>
        }.into_any()
    } else {
        view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let message = message.clone();
                ecriture.lancer(async move {
                    session::client().cg_avancer_note_frais(id, action).await?;
                    Ok(message)
                })
            })>{libelle}</Bouton>
        }
        .into_any()
    }
}

#[component]
fn ModifierReglages(actuels: NoteFraisParametreDto, ecriture: Ecriture) -> impl IntoView {
    let note = RwSignal::new(saisie_depuis_centimes(actuels.plafond_note_centimes));
    let ligne = RwSignal::new(saisie_depuis_centimes(actuels.plafond_ligne_centimes));
    let anciennete = RwSignal::new(actuels.anciennete_max_jours.to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Modifier les réglages"</summary>
            <ChampTexte id="nf-r-note" libelle="Plafond d'une note avant la direction (€)" valeur=note inputmode="decimal"/>
            <ChampTexte id="nf-r-ligne" libelle="Plafond d'une dépense sans motif (€)" valeur=ligne inputmode="decimal"/>
            <ChampTexte id="nf-r-age" libelle="Ancienneté maximale d'une dépense (jours)" valeur=anciennete inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_parametres_notes(&note.get_untracked(), &ligne.get_untracked(), &anciennete.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_modifier_notes_frais_parametres(&b).await?;
                            Ok("Réglages des notes de frais enregistrés.".to_string())
                        })
                    }
                }
            })>"Enregistrer les réglages"</Bouton>
        </details>
    }
}

#[component]
fn ModifierTranche(tranche: BaremeKmDto, ecriture: Ecriture) -> impl IntoView {
    let id = tranche.id;
    let d1 = RwSignal::new(tranche.d1_max_km.to_string());
    let d2 = RwSignal::new(tranche.d2_max_km.to_string());
    let t1 = RwSignal::new(saisie_depuis_millimes(tranche.tranche1_milli));
    let t2 = RwSignal::new(saisie_depuis_millimes(tranche.tranche2_milli));
    let forfait = RwSignal::new(saisie_depuis_centimes(tranche.tranche2_forfait_centimes));
    let t3 = RwSignal::new(saisie_depuis_millimes(tranche.tranche3_milli));
    let erreur = RwSignal::new(None::<String>);
    let resume = format!(
        "Modifier la tranche {} à {} CV",
        tranche.cv_min, tranche.cv_max
    );
    view! {
        <details>
            <summary>{resume}</summary>
            <ChampTexte id=format!("nf-b-d1-{id}") libelle="Première borne (km)" valeur=d1 inputmode="numeric"/>
            <ChampTexte id=format!("nf-b-t1-{id}") libelle="Jusqu'à la première borne (€ par km)" valeur=t1 inputmode="decimal"/>
            <ChampTexte id=format!("nf-b-d2-{id}") libelle="Seconde borne (km)" valeur=d2 inputmode="numeric"/>
            <ChampTexte id=format!("nf-b-t2-{id}") libelle="Entre les deux bornes (€ par km)" valeur=t2 inputmode="decimal"/>
            <ChampTexte id=format!("nf-b-f-{id}") libelle="Forfait ajouté entre les deux bornes (€)" valeur=forfait inputmode="decimal"/>
            <ChampTexte id=format!("nf-b-t3-{id}") libelle="Au-delà de la seconde borne (€ par km)" valeur=t3 inputmode="decimal"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let saisie = SaisieBareme {
                    d1: &d1.get_untracked(),
                    d2: &d2.get_untracked(),
                    tranche1: &t1.get_untracked(),
                    tranche2: &t2.get_untracked(),
                    forfait: &forfait.get_untracked(),
                    tranche3: &t3.get_untracked(),
                };
                match composer_bareme(saisie) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_modifier_bareme_km(id, &b).await?;
                            Ok("Tranche du barème enregistrée et confirmée.".to_string())
                        })
                    }
                }
            })>"Enregistrer la tranche"</Bouton>
        </details>
    }
}
