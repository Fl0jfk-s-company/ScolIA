//! Discipline, lot D8 : commission éducative (socle 13).
//!
//! | Écran | Adresse |
//! |---|---|
//! | Membres, cas à saisir, proposition d'un cas, planification, cas d'un élève | `/web/discipline/commission` |
//! | Une séance : cas inscrits, invitation des familles, examen, clôture, annulation | `/web/discipline/commission/:id` |
//!
//! Règles d'écran : la commission n'inflige aucune sanction ; seule la direction saisit un cas, et le serveur décide
//! des droits (`discipline.commission.gerer`), des horaires, de l'invitation envoyée à la famille et des refus. L'écran
//! montre ces décisions telles quelles.

use ent_types::discipline_d8::{
    CasDto, EcheancesEducativesDto, MembreCommissionDto, MesureProposeeBody,
    SeanceCommissionDetailDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::est_direction;
use super::modele_d3::options;
use super::modele_d8::{
    corps_cas, corps_examen, corps_fin_membre, corps_inscription, corps_membre_commission,
    corps_mesure_proposee, corps_saisine, corps_seance_commission, libelle_etat_cas,
    libelle_etat_seance, libelle_motif_commission, libelle_nature_mesure, libelle_qualite,
    motif_requis, ton_etat_cas, SaisieMesureProposee, MOTIFS_COMMISSION, QUALITES_COMMISSION,
};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

const RACINE: &str = "/web/discipline/commission";

fn lien_seance(id: Uuid) -> String {
    format!("{RACINE}/{id}")
}

fn avec_choisir(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(options(liste));
    v
}

fn ton(code: &str) -> TonEtat {
    match ton_etat_cas(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

// ═══════════════════════════ Commission ═══════════════════════════

#[component]
pub fn PageCommission() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Commission éducative"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Commission éducative".to_string()
            sous_titre="Examiner une situation avec l'élève et sa famille, sans sanction : proposer des mesures éducatives.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <CasEnAttente version=version ecriture=ecriture/>
        <ProposerCas ecriture=ecriture/>
        <Planifier ecriture=ecriture/>
        <CasEleve/>
        <Membres version=version ecriture=ecriture/>
    }
}

#[component]
fn CasEnAttente(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let echeances = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_echeances_educatives().await }
    });
    view! {
        <section class="ra-section" aria-labelledby="com-attente">
            <h2 id="com-attente" class="vs-section-titre">"Cas en attente"</h2>
            {move || match echeances.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des cas en attente…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echeances.refetch())/> }.into_any(),
                Some(Ok(e)) => view! { <ContenuAttente e=e ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuAttente(e: EcheancesEducativesDto, ecriture: Ecriture) -> impl IntoView {
    let vide = e.cas_a_saisir.is_empty() && e.cas_a_inscrire.is_empty();
    view! {
        {vide.then(|| view! { <EtatVide titre="Rien en attente".to_string()>"Aucun cas à saisir ni à inscrire à une séance."</EtatVide> })}
        {(!e.cas_a_saisir.is_empty()).then(|| view! {
            <h3>"À saisir par la direction"</h3>
            <ul class="dis-personnes">
                {e.cas_a_saisir.into_iter().map(|c| view! { <CarteCasASaisir c=c ecriture=ecriture/> }).collect_view()}
            </ul>
        })}
        {(!e.cas_a_inscrire.is_empty()).then(|| view! {
            <h3>"Saisis, en attente d'une séance"</h3>
            <p class="texte-attenue">"Planifiez une séance ci-dessous, puis inscrivez-y ces cas depuis la séance."</p>
            <ul class="dis-personnes">
                {e.cas_a_inscrire.into_iter().map(|c| view! { <li class="dis-personne"><ResumeCas c=c/></li> }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn ResumeCas(c: CasDto) -> impl IntoView {
    view! {
        <p>
            <strong><NomEleve eleve=c.eleve_id/></strong>" · "{libelle_motif_commission(&c.motif)}" "
            <Badge libelle=libelle_etat_cas(&c.etat) ton=ton(&c.etat)/>
        </p>
        <p>{c.expose.clone()}</p>
        {c.horaire.map(|h| view! { <p class="texte-attenue">{format!("Famille attendue le {}", date_heure_paris(h))}</p> })}
        {c.seance_id.map(|s| view! { <LienBouton href=lien_seance(s) variante=Variante::Secondaire>"Ouvrir la séance"</LienBouton> })}
    }
}

#[component]
fn CarteCasASaisir(c: CasDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let motif = RwSignal::new(String::new());
    let accepter = move |_| match corps_saisine(true, "") {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_saisir_cas(id, &corps)
                .await
                .map(|_| "Commission saisie.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let refuser = move |_| match corps_saisine(false, &motif.get_untracked()) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_saisir_cas(id, &corps)
                .await
                .map(|_| "Saisine refusée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    // Saisir ou refuser : la direction seule, avec le droit de la commission.
    let direction = est_direction();
    let moteur = use_droits_moteur();
    let decide =
        Memo::new(move |_| direction.get() && moteur.get().a("discipline.commission.gerer"));
    view! {
        <li class="dis-personne">
            <ResumeCas c=c/>
            {move || decide.get().then(|| view! {
                <ZoneTexte id=format!("com-refus-{id}") libelle="Motif (pour refuser)" valeur=motif/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(accepter)>"Saisir la commission"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(refuser)>"Refuser la saisine"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn ProposerCas(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)));
    let motif = RwSignal::new(String::new());
    let expose = RwSignal::new(String::new());
    let proposer = move |_| match corps_cas(
        eleve.get_untracked().map(|(u, _)| u),
        &motif.get_untracked(),
        &expose.get_untracked(),
    ) {
        Ok(corps) => {
            ecriture.lancer(async move {
                session::client()
                    .discipline_proposer_cas(&corps)
                    .await
                    .map(|_| {
                        // Vidé au succès seulement : un refus garde la saisie.
                        let _ = expose.try_set(String::new());
                        "Cas proposé à la direction.".to_string()
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="com-proposer">
            <h2 id="com-proposer" class="vs-section-titre">"Proposer un cas"</h2>
            <p class="texte-attenue">"La direction décide ensuite de saisir ou non la commission."</p>
            <RechercheEleve id="com-eleve-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Proposer" on_choisir=choisir/>
            {move || eleve.get().map(|(_, nom)| view! { <p>"Élève : "<strong>{nom}</strong></p> })}
            <Selection id="com-motif" libelle="Motif" valeur=motif options=avec_choisir(MOTIFS_COMMISSION) requis=true/>
            <ZoneTexte id="com-expose" libelle="Exposé de la situation" valeur=expose requis=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(proposer)>"Proposer le cas"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Planifier(ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let president = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| president.set(Some(c)));
    let cree = RwSignal::new(None::<(Uuid, String)>);
    let planifier = move |_| match corps_seance_commission(
        &jour.get_untracked(),
        &heure.get_untracked(),
        &lieu.get_untracked(),
        president.get_untracked().map(|(u, _)| u),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            let s = session::client()
                .discipline_planifier_commission(&corps)
                .await?;
            cree.set(Some((s.id, s.numero.clone())));
            Ok(format!("Séance {} planifiée.", s.numero))
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="com-planifier">
            <h2 id="com-planifier" class="vs-section-titre">"Planifier une séance"</h2>
            <ChampTexte id="com-s-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id="com-s-heure" libelle="Heure" valeur=heure genre="time" requis=true/>
            <ChampTexte id="com-s-lieu" libelle="Lieu" valeur=lieu requis=true/>
            <RecherchePersonnel id="com-s-pres-q" libelle="Rechercher le président de séance" action="Désigner le président" on_choisir=choisir/>
            {move || president.get().map(|(_, nom)| view! { <p>"Président : "<strong>{nom}</strong></p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(planifier)>"Planifier la séance"</Bouton>
            </div>
            {move || cree.get().map(|(id, numero)| view! {
                <p>{format!("Séance {numero} créée. ")}<LienBouton href=lien_seance(id) variante=Variante::Secondaire>"Ouvrir la séance"</LienBouton></p>
            })}
        </section>
    }
}

#[component]
fn CasEleve() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)));
    view! {
        <section class="ra-section" aria-labelledby="com-eleve">
            <h2 id="com-eleve" class="vs-section-titre">"Retrouver les cas d'un élève"</h2>
            <RechercheEleve id="com-ce-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Voir les cas de" on_choisir=choisir/>
            {move || eleve.get().map(|(id, nom)| view! { <ListeCasEleve id=id nom=nom/> })}
        </section>
    }
}

#[component]
fn ListeCasEleve(id: Uuid, nom: String) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().discipline_cas_eleve(id).await });
    view! {
        <h3>{format!("Cas de {nom}")}</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des cas…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun cas de commission pour cet élève."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|c| view! { <li class="dis-personne"><ResumeCas c=c/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Membres(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_membres_commission().await }
    });
    let qualite = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let personne = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| personne.set(Some(c)));
    let ajouter = move |_| match corps_membre_commission(
        personne.get_untracked().map(|(u, _)| u),
        &qualite.get_untracked(),
        &debut.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_ajouter_membre_commission(&corps)
                .await
                .map(|_| "Membre ajouté à la commission.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="com-membres">
            <h2 id="com-membres" class="vs-section-titre">"Membres de la commission"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des membres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun membre".to_string()>"La commission n'a encore aucun membre."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|m| view! { <LigneMembre m=m ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Ajouter un membre"</h3>
            <RecherchePersonnel id="com-m-q" libelle="Rechercher la personne" action="Ajouter" on_choisir=choisir/>
            {move || personne.get().map(|(_, nom)| view! { <p>"Personne : "<strong>{nom}</strong></p> })}
            <Selection id="com-m-qualite" libelle="Qualité" valeur=qualite options=avec_choisir(QUALITES_COMMISSION) requis=true/>
            <ChampTexte id="com-m-debut" libelle="Début (facultatif, aujourd'hui par défaut)" valeur=debut genre="date"/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter le membre"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn LigneMembre(m: MembreCommissionDto, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let ouvert = RwSignal::new(false);
    let fin = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let motif = RwSignal::new(String::new());
    let terminer = move |_| match corps_fin_membre(&fin.get_untracked(), &motif.get_untracked()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_terminer_membre_commission(id, &corps)
                    .await
                    .map(|_| "Mandat terminé.".to_string())
            });
        }
        Err(msg) => ecriture.erreur.set(Some(msg)),
    };
    let actif = m.fin.is_none();
    view! {
        <li class="dis-personne">
            <p>
                <strong>{m.nom.clone().unwrap_or_else(|| "Membre".to_string())}</strong>" · "{libelle_qualite(&m.qualite)}
                {format!(" · depuis le {}", date_longue(m.debut))}
                {m.fin.map(|f| format!(" jusqu'au {}", date_longue(f)))}
            </p>
            {actif.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Mettre fin au mandat"</Bouton>
                </div>
                {move || ouvert.get().then(|| view! {
                    <ChampTexte id=format!("com-fin-{id}") libelle="Fin du mandat" valeur=fin genre="date" requis=true/>
                    <ZoneTexte id=format!("com-fin-m-{id}") libelle="Motif" valeur=motif requis=true/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Danger on_click=Callback::new(terminer)>"Confirmer"</Bouton>
                    </div>
                })}
            })}
        </li>
    }
}

// ═══════════════════════════ Une séance ═══════════════════════════

#[component]
pub fn PageSeanceCommission() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|v| Uuid::parse_str(&v).ok())
    };
    view! {
        <Title text="Séance de commission éducative"/>
        {move || match id() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Séance introuvable".to_string()>"Cette adresse n'est pas celle d'une séance."</Alerte> }.into_any(),
            Some(id) => view! { <ContenuSeance id=id/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuSeance(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Au-dessus de la ressource : l'invitation survit au rechargement de la séance.
    let invitation = RwSignal::new(None::<String>);
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_seance_commission(id).await }
    });
    view! {
        <EnTetePage
            surtitre="Discipline · Commission éducative".to_string()
            titre="Séance de commission".to_string()
            sous_titre="Cas inscrits, invitation des familles, examen et compte rendu.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><LienBouton href=RACINE.to_string() variante=Variante::Secondaire>"Retour à la commission"</LienBouton></p>
        {move || match detail.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la séance…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <CorpsSeance d=d version=version ecriture=ecriture invitation=invitation/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsSeance(
    d: SeanceCommissionDetailDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    invitation: RwSignal<Option<String>>,
) -> impl IntoView {
    let s = d.seance.clone();
    let id = s.id;
    let planifiee = s.etat == "planifiee";
    let tenue_ton = match s.etat.as_str() {
        "tenue" => TonEtat::Ok,
        "planifiee" => TonEtat::Info,
        _ => TonEtat::Neutre,
    };
    let clore = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_clore_commission(id)
                .await
                .map(|_| "Séance close.".to_string())
        })
    };
    let attente = d.cas.iter().any(|c| c.etat == "inscrit");
    let confirmation = RwSignal::new(false);
    view! {
        <section class="ra-section" aria-labelledby="se-resume">
            <h2 id="se-resume" class="vs-section-titre">{format!("Séance {}", s.numero)}</h2>
            <p>
                {date_heure_paris(s.debut)}" · "{s.lieu.clone()}" "
                <Badge libelle=libelle_etat_seance(&s.etat) ton=tenue_ton/>
                {s.reprise.then(|| view! { " "<Badge libelle="Reprise" ton=TonEtat::Neutre/> })}
            </p>
            {s.etat_motif.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif : {m}")}</p> })}
        </section>
        {planifiee.then(|| view! { <Inscrire seance=id version=version ecriture=ecriture invitation=invitation/> })}
        <section class="ra-section" aria-labelledby="se-cas">
            <h2 id="se-cas" class="vs-section-titre">"Cas de la séance"</h2>
            {d.cas.is_empty().then(|| view! { <p class="texte-attenue">"Aucun cas inscrit."</p> })}
            <ul class="dis-personnes">
                {d.cas.into_iter().map(|c| view! { <CarteCasSeance c=c planifiee=planifiee ecriture=ecriture/> }).collect_view()}
            </ul>
            {planifiee.then(|| view! {
                {attente.then(|| view! { <p class="texte-attenue">"Des cas inscrits n'ont pas encore été examinés : la clôture sera refusée tant que le serveur l'exige."</p> })}
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmation.set(true))>"Clore la séance"</Bouton>
                </div>
                <Confirmation ouvert=confirmation id="se-clore".to_string() titre="Clore la séance ?".to_string()
                    message="Une séance close ne reçoit plus de cas ni d'examen.".to_string()
                    libelle_confirmer="Clore" libelle_annuler="Retour" danger=true
                    on_confirmer=Callback::new(clore)/>
            })}
        </section>
        {planifiee.then(|| view! { <Annuler seance=id ecriture=ecriture/> })}
    }
}

#[component]
fn Inscrire(
    seance: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    invitation: RwSignal<Option<String>>,
) -> impl IntoView {
    let attente = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_echeances_educatives().await }
    });
    let cas = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let inscrire = move |_| match corps_inscription(
        &cas.get_untracked(),
        &jour.get_untracked(),
        &heure.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            let i = session::client()
                .discipline_inscrire_cas(seance, &corps)
                .await?;
            let _ = invitation.try_set(Some(i.invitation));
            Ok("Cas inscrit : la famille est invitée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="se-inscrire">
            <h2 id="se-inscrire" class="vs-section-titre">"Inscrire un cas"</h2>
            {move || match attente.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des cas à inscrire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| attente.refetch())/> }.into_any(),
                Some(Ok(e)) if e.cas_a_inscrire.is_empty() => view! { <p class="texte-attenue">"Aucun cas saisi n'attend de séance."</p> }.into_any(),
                Some(Ok(e)) => {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(e.cas_a_inscrire.iter().map(|c| (c.id.to_string(), format!("{} · {}", libelle_motif_commission(&c.motif), c.expose.chars().take(60).collect::<String>()))));
                    view! {
                        <Selection id="se-i-cas" libelle="Cas à inscrire" valeur=cas options=o requis=true/>
                        <ChampTexte id="se-i-jour" libelle="Jour d'accueil de la famille" valeur=jour genre="date" requis=true/>
                        <ChampTexte id="se-i-heure" libelle="Heure d'accueil de la famille" valeur=heure genre="time" requis=true/>
                        <div class="dis-actions">
                            <Bouton variante=Variante::Primaire on_click=Callback::new(inscrire)>"Inscrire et inviter la famille"</Bouton>
                        </div>
                    }.into_any()
                }
            }}
            {move || invitation.get().map(|t| view! {
                <Alerte niveau=Niveau::Info titre="Invitation adressée à la famille".to_string()><p>{t}</p></Alerte>
            })}
        </section>
    }
}

#[component]
fn CarteCasSeance(c: CasDto, planifiee: bool, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let inscrit = c.etat == "inscrit";
    let motif = RwSignal::new(String::new());
    let desinscrire = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_desinscrire_cas(id)
                .await
                .map(|_| "Cas désinscrit de la séance.".to_string())
        })
    };
    let confirmation = RwSignal::new(false);
    let retirer = move |confirme: bool| match motif_requis(&motif.get_untracked()) {
        Ok(m) if confirme => ecriture.lancer(async move {
            session::client()
                .discipline_retirer_cas(id, &m)
                .await
                .map(|_| "Cas retiré.".to_string())
        }),
        Ok(_) => confirmation.set(true),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <li class="dis-personne">
            <ResumeCas c=c.clone()/>
            {c.compte_rendu.clone().map(|t| view! { <p><strong>"Compte rendu : "</strong>{t}</p> })}
            {c.propositions.clone().map(|t| view! { <p class="texte-attenue">{format!("Propositions : {t}")}</p> })}
            {c.presents.clone().map(|t| view! { <p class="texte-attenue">{format!("Présents : {t}")}</p> })}
            {c.examine_le.map(|d| view! { <p class="texte-attenue">{format!("Examiné le {}", date_heure_paris(d))}</p> })}
            {c.etat_motif.clone().map(|t| view! { <p class="texte-attenue">{format!("Motif : {t}")}</p> })}
            {(planifiee && inscrit).then(|| view! {
                <Examen cas=id ecriture=ecriture/>
                <ZoneTexte id=format!("se-ret-{id}") libelle="Motif (pour retirer le cas ; désinscrire n'en demande pas)" valeur=motif/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(desinscrire)>"Désinscrire de la séance"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| retirer(false))>"Retirer le cas"</Bouton>
                </div>
                <Confirmation ouvert=confirmation id=format!("se-ret-conf-{id}") titre="Retirer le cas ?".to_string()
                    message="L'élève ne sera plus examiné par la commission pour ce cas.".to_string()
                    libelle_confirmer="Retirer le cas" libelle_annuler="Retour" danger=true
                    on_confirmer=Callback::new(move |_| retirer(true))/>
            })}
        </li>
    }
}

#[component]
fn Examen(cas: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let presents = RwSignal::new(String::new());
    let propositions = RwSignal::new(String::new());
    let compte_rendu = RwSignal::new(String::new());
    let mesures = RwSignal::new(Vec::<(MesureProposeeBody, String)>::new());
    let types = LocalResource::new(|| async { session::client().discipline_mesure_types().await });
    let type_id = RwSignal::new(String::new());
    let precision = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let echeance = RwSignal::new(String::new());
    let responsable = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| responsable.set(Some(c)));
    let ajouter = move |_| {
        let saisie = SaisieMesureProposee {
            type_id: type_id.get_untracked(),
            responsable: responsable.get_untracked().map(|(u, _)| u),
            debut: debut.get_untracked(),
            echeance: echeance.get_untracked(),
            precision: precision.get_untracked(),
        };
        match corps_mesure_proposee(&saisie) {
            Ok(m) => {
                let libelle = format!(
                    "{} · responsable {} · bilan le {}",
                    types
                        .get_untracked()
                        .and_then(|r| r.ok())
                        .and_then(|l| l.into_iter().find(|t| t.id == m.type_id))
                        .map(|t| format!("{} ({})", t.libelle, libelle_nature_mesure(&t.nature)))
                        .unwrap_or_else(|| "Mesure".to_string()),
                    responsable
                        .get_untracked()
                        .map(|(_, n)| n)
                        .unwrap_or_default(),
                    date_longue(m.echeance_bilan),
                );
                mesures.update(|l| l.push((m, libelle)));
                type_id.set(String::new());
                precision.set(String::new());
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let examiner = move |_| {
        let l: Vec<MesureProposeeBody> = mesures
            .get_untracked()
            .into_iter()
            .map(|(m, _)| m)
            .collect();
        match corps_examen(
            &presents.get_untracked(),
            &propositions.get_untracked(),
            &compte_rendu.get_untracked(),
            l,
        ) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    let r = session::client()
                        .discipline_examiner_cas(cas, &corps)
                        .await?;
                    Ok(format!(
                        "Cas examiné, {} mesure(s) éducative(s) prévue(s).",
                        r.mesures.len()
                    ))
                });
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Examiner le cas"</Bouton>
        </div>
        {move || ouvert.get().then(|| view! {
            <ChampTexte id=format!("ex-presents-{cas}") libelle="Présents (facultatif)" valeur=presents/>
            <ZoneTexte id=format!("ex-compte-{cas}") libelle="Compte rendu" valeur=compte_rendu requis=true/>
            <ZoneTexte id=format!("ex-prop-{cas}") libelle="Propositions (facultatif)" valeur=propositions/>
            <h3>"Mesures éducatives décidées"</h3>
            {move || {
                let l = mesures.get();
                l.is_empty().then(|| view! { <p class="texte-attenue">"Aucune mesure ajoutée."</p> })
            }}
            <ul class="dis-personnes">
                {move || mesures.get().into_iter().enumerate().map(|(i, (_, l))| view! {
                    <li class="dis-personne">
                        {l}
                        <div class="dis-actions">
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mesures.update(|v| { v.remove(i); }))>"Retirer cette mesure"</Bouton>
                        </div>
                    </li>
                }).collect_view()}
            </ul>
            {move || match types.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(l.into_iter().filter(|t| t.actif).map(|t| (t.id.to_string(), format!("{} ({})", t.libelle, libelle_nature_mesure(&t.nature)))));
                    view! { <Selection id=format!("ex-type-{cas}") libelle="Type de mesure" valeur=type_id options=o/> }.into_any()
                }
            }}
            <ZoneTexte id=format!("ex-prec-{cas}") libelle="Précision de la mesure (facultatif)" valeur=precision/>
            <ChampTexte id=format!("ex-debut-{cas}") libelle="Début" valeur=debut genre="date"/>
            <ChampTexte id=format!("ex-ech-{cas}") libelle="Bilan de la mesure le" valeur=echeance genre="date"/>
            <RecherchePersonnel id=format!("ex-resp-{cas}") libelle="Rechercher le responsable de la mesure" action="Désigner le responsable" on_choisir=choisir/>
            {move || responsable.get().map(|(_, nom)| view! { <p>"Responsable : "<strong>{nom}</strong></p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter la mesure"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(examiner)>"Enregistrer l'examen"</Bouton>
            </div>
        })}
    }
}

#[component]
fn Annuler(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let annuler = move |_| match motif_requis(&motif.get_untracked()) {
        Ok(m) => ecriture.lancer(async move {
            session::client()
                .discipline_annuler_commission(seance, &m)
                .await
                .map(|_| "Séance annulée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="se-annuler">
            <h2 id="se-annuler" class="vs-section-titre">"Annuler la séance"</h2>
            <ZoneTexte id="se-a-motif" libelle="Motif de l'annulation" valeur=motif requis=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(annuler)>"Annuler la séance"</Bouton>
            </div>
        </section>
    }
}
