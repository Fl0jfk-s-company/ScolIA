//! Pièces demandées aux familles hors inscriptions (socle 7, lot D5) : contrôle et demande à une classe
//! (`/web/documents/pieces`), suivi sur les documents d'un élève, dépôt depuis « Mes documents ».
//! Le serveur relit les droits à chaque geste.

mod modele;

use ent_types::documents_pieces::{
    ControlerPieceBody, DemanderPieceBody, DeposerPieceBody, PieceAControlerDto, PieceManquanteDto,
};
use ent_web_api::lien_fichier_piece;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::inscriptions::pieces::DepotPiece;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps;
use modele::{bilan_demande, libelle_etat, libelle_refus, saisie_demande, MOTIFS_REFUS};

#[component]
pub fn PagePieces() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Pièces demandées"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Pièces demandées".to_string()
            sous_titre="Demandez une pièce à une classe et contrôlez ce que les familles ont déposé.".to_string()
        />
        {move || {
            let m = moteur.get();
            if m.a("documents.pieces.demander") || m.a("documents.pieces.controler") {
                view! {
                    {m.a("documents.pieces.controler").then(|| view! { <AControler/> })}
                    {m.a("documents.pieces.demander").then(|| view! { <DemanderAUneClasse/> })}
                }.into_any()
            } else {
                view! { <AccesRefuse message="Les pièces demandées sont réservées au personnel qui les demande ou les contrôle."/> }.into_any()
            }
        }}
    }
}

#[component]
fn AControler() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pieces_a_controler().await }
    });
    view! {
        <section class="pile" aria-labelledby="pd-controler">
            <h2 id="pd-controler" class="vs-section-titre">"À contrôler"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des pièces…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à contrôler" message="Les pièces déposées apparaissent ici après l'analyse antivirus."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="pile">{l.into_iter().map(|p| view! { <LigneAControler p=p ecriture=ecriture/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneAControler(p: PieceAControlerDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.piece_id;
    let motif = RwSignal::new(MOTIFS_REFUS[0].0.to_string());
    let commentaire = RwSignal::new(String::new());
    let jusqu_au = RwSignal::new(String::new());
    let decider = move |decision: &'static str| {
        let corps = ControlerPieceBody {
            decision: decision.into(),
            valable_jusqu_au: jusqu_au.get_untracked().parse().ok(),
            motif: (decision == "refuser").then(|| motif.get_untracked()),
            commentaire: Some(commentaire.get_untracked()).filter(|c| !c.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().pieces_controler(id, &corps).await?;
            Ok(if decision == "accepter" {
                "Pièce acceptée."
            } else {
                "Pièce refusée : la famille est prévenue."
            }
            .to_string())
        });
    };
    let options: Vec<(String, String)> = MOTIFS_REFUS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <li class="pile carte">
            <h3>{format!("{} : {}", p.sujet_nom, p.libelle)}</h3>
            {p.attendu.map(|a| view! { <p class="texte-attenue">{format!("Attendu : {a}")}</p> })}
            {p.desarmement.map(|d| view! { <p class="texte-attenue">{d}</p> })}
            <p><a href=lien_fichier_piece(id) rel="external">{format!("Ouvrir le PDF ({} p.)", p.nb_pages)}</a></p>
            <ChampTexte id=format!("pd-fin-{id}") libelle="Valable jusqu'au (si la pièce porte une date)" valeur=jusqu_au genre="date"/>
            <Selection id=format!("pd-motif-{id}") libelle="Motif en cas de refus" valeur=motif options=options/>
            <ChampTexte id=format!("pd-com-{id}") libelle="Commentaire (exigé pour « autre »)" valeur=commentaire/>
            <div class="barre-actions">
                <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(move |_| decider("accepter"))>"Accepter"</Bouton>
                <Bouton variante=Variante::Discret en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| decider("refuser"))>"Refuser"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn DemanderAUneClasse() -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let classes =
        LocalResource::new(
            move || async move { session::client().classes(temps::aujourdhui()).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let envoyer = Callback::new(move |b: DemanderPieceBody| {
        let Ok(id) = Uuid::parse_str(&classe.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez une classe.".into()));
            return;
        };
        ecriture.lancer(async move {
            let detail = session::client().classe(id, temps::aujourdhui()).await?;
            let mut b = b;
            b.eleve_ids = detail.eleves.iter().map(|e| e.id).collect();
            let r = session::client().pieces_demander(&b).await?;
            Ok(bilan_demande(&r))
        });
    });
    view! {
        <section class="pile" aria-labelledby="pd-demander">
            <h2 id="pd-demander" class="vs-section-titre">"Demander à une classe"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match classes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une classe".to_string()))
                        .chain(l.into_iter().map(|c| (c.id.to_string(), c.libelle)))
                        .collect();
                    view! { <Selection id="pd-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
                }
            }}
            <FormulaireDemande prefixe="pd" envoyer=envoyer en_cours=Signal::derive(move || ecriture.en_cours.get())/>
        </section>
    }
}

/// Type, motif, date limite, obligatoire : les destinataires sont fournis par l'appelant.
#[component]
fn FormulaireDemande(
    prefixe: &'static str,
    envoyer: Callback<DemanderPieceBody>,
    #[prop(into)] en_cours: Signal<bool>,
) -> impl IntoView {
    let type_code = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let obligatoire = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let types = LocalResource::new(move || async move { session::client().pieces_types().await });
    view! {
        <form class="pile carte" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match saisie_demande(&type_code.get_untracked(), &motif.get_untracked(), &echeance.get_untracked(), obligatoire.get_untracked()) {
                Ok(b) => { erreur.set(None); envoyer.run(b); }
                Err(m) => erreur.set(Some(m)),
            }
        }>
            {move || types.get().and_then(Result::ok).map(|l| {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une pièce".to_string()))
                    .chain(l.into_iter().map(|t| (t.code, t.libelle)))
                    .collect();
                view! { <Selection id=format!("{prefixe}-type") libelle="Pièce" valeur=type_code options=options requis=true/> }
            })}
            <ChampTexte id=format!("{prefixe}-motif") libelle="Motif, lu par la famille" valeur=motif requis=true/>
            <ChampTexte id=format!("{prefixe}-echeance") libelle="Date limite (facultative)" valeur=echeance genre="date"/>
            <Case id=format!("{prefixe}-oblig") libelle="Pièce obligatoire" coche=obligatoire/>
            {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            <Bouton soumettre=true en_cours=en_cours>"Demander"</Bouton>
        </form>
    }
}

/// Sur les documents d'un élève : ce qui manque, relance, abandon, nouvelle demande.
#[component]
pub fn PiecesEleve(eleve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pieces_de_l_eleve(eleve).await }
    });
    let envoyer = Callback::new(move |mut b: DemanderPieceBody| {
        b.eleve_ids = vec![eleve];
        ecriture.lancer(async move {
            let r = session::client().pieces_demander(&b).await?;
            Ok(bilan_demande(&r))
        });
    });
    view! {
        {move || moteur.get().a("documents.pieces.demander").then(|| view! {
            <section class="pile" aria-labelledby="pd-eleve">
                <h2 id="pd-eleve" class="vs-section-titre">"Pièces demandées"</h2>
                <RetourEcriture ecriture=ecriture/>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des pièces…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune pièce attendue."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="pile">{l.into_iter().map(|p| view! { <LigneSuivie p=p ecriture=ecriture/> }).collect_view()}</ul>
                    }.into_any(),
                }}
                <FormulaireDemande prefixe="pde" envoyer=envoyer en_cours=Signal::derive(move || ecriture.en_cours.get())/>
            </section>
        })}
    }
}

#[component]
fn LigneSuivie(p: PieceManquanteDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.demande_id;
    let motif_abandon = RwSignal::new(String::new());
    view! {
        <li class="pile carte">
            <p><strong>{p.libelle.clone()}</strong> " " <Badge libelle=libelle_etat(&p.etat)/></p>
            <p class="texte-attenue">{p.motif.clone()}</p>
            {p.echeance.map(|d| view! { <p class="texte-attenue">{format!("Attendue avant le {}", d.format("%d/%m/%Y"))}</p> })}
            <div class="barre-actions">
                <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let n = session::client().pieces_relancer(id).await?;
                        Ok(if n == 0 { "Déjà relancée aujourd'hui, ou personne à prévenir.".to_string() } else { "Relance envoyée.".to_string() })
                    }))>"Relancer"</Bouton>
            </div>
            <ChampTexte id=format!("pd-abandon-{id}") libelle="Motif d'abandon" valeur=motif_abandon/>
            <Bouton variante=Variante::Discret en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let m = motif_abandon.get_untracked();
                    ecriture.lancer(async move {
                        session::client().pieces_annuler(id, m).await?;
                        Ok("Demande abandonnée.".to_string())
                    })
                })>"Ne plus demander"</Bouton>
        </li>
    }
}

/// « Mes documents » : ce que l'établissement attend de moi, avec le dépôt.
#[component]
pub fn MesPieces() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pieces_mes_demandes().await }
    });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|sujets| view! {
            <section class="pile" aria-labelledby="pd-miennes">
                <h2 id="pd-miennes" class="vs-section-titre">"Pièces à fournir"</h2>
                <RetourEcriture ecriture=ecriture/>
                {sujets.into_iter().map(|s| {
                    let titre = if s.prenom.is_empty() { "Pour moi".to_string() } else { format!("Pour {}", s.prenom) };
                    view! {
                        <h3>{titre}</h3>
                        <ul class="pile">{s.lignes.into_iter().map(|p| view! { <LigneADeposer p=p ecriture=ecriture/> }).collect_view()}</ul>
                    }
                }).collect_view()}
            </section>
        })}
    }
}

#[component]
fn LigneADeposer(p: PieceManquanteDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.demande_id;
    let a_deposer = matches!(p.etat.as_str(), "a_fournir" | "refusee" | "perimee");
    view! {
        <li class="pile carte">
            <p><strong>{p.libelle.clone()}</strong> " " <Badge libelle=libelle_etat(&p.etat)/></p>
            <p class="texte-attenue">{p.motif.clone()}</p>
            {p.echeance.map(|d| view! { <p class="texte-attenue">{format!("À déposer avant le {}", d.format("%d/%m/%Y"))}</p> })}
            {p.refus_motif.as_deref().map(|m| view! { <p role="note">{format!("Refusée : {}", libelle_refus(m))}</p> })}
            {a_deposer.then(|| view! {
                <p class="texte-attenue">{p.conseil.clone()}</p>
                <DepotPiece champ=format!("pd-fichier-{id}") libelle=p.libelle.clone()
                    en_cours=Signal::derive(move || ecriture.en_cours.get())
                    envoyer=Callback::new(move |c: ent_types::inscriptions_pieces::DepotFichiersBody| {
                        ecriture.lancer(async move {
                            session::client().pieces_deposer(id, &DeposerPieceBody { fichiers: c.fichiers }).await?;
                            Ok("Pièce envoyée. Elle sera contrôlée par l'établissement.".to_string())
                        });
                    })/>
            })}
        </li>
    }
}
