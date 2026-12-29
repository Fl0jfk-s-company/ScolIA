//! Écran des pièces entrantes (CG20, CG21 réduit) : dépôt, file, validation à deux couches, classement, quarantaine, exactitude.
//! Le serveur décide de tout (droits, antivirus, doublon, lecture, contrôles) ; l'écran n'affiche que ce qui peut réussir.

use ent_types::comptabilite_pieces::{ChampLuDto, FiltrePieces, PieceDetailDto, PieceEntranteDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::{
    a_un, composer_facture_piece, message_section, ActionMotif, EditeurLignes, Lignes,
};
use super::courriel::Courriels;
use super::modele::*;
use crate::modules::cahier::fichiers::{
    lire_fichier_choisi, ouvrir_adresse, FichierChoisi, Lecture,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const LECTURE: [&str; 3] = [
    "factures_fournisseurs.deposer",
    "factures_fournisseurs.gerer",
    "factures_fournisseurs.valider",
];
const SAISIE: [&str; 2] = [
    "factures_fournisseurs.deposer",
    "factures_fournisseurs.gerer",
];

fn ton_etat(e: &str) -> TonEtat {
    match e {
        "validee" => TonEtat::Ok,
        "quarantaine" | "rejetee" => TonEtat::Mal,
        "a_valider" | "a_lire" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PagePieces() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let section = RwSignal::new("a_valider".to_string());
    let recherche = RwSignal::new(String::new());
    let choisie = RwSignal::new(None::<Uuid>);
    let options = vec![
        OptionSegment::new("a_valider", "À valider"),
        OptionSegment::new("validee", "Validées"),
        OptionSegment::new("classee", "Classées"),
        OptionSegment::new("rejetee", "Rejetées"),
        OptionSegment::new("quarantaine", "En quarantaine"),
        OptionSegment::new("exactitude", "Exactitude de la lecture"),
        OptionSegment::new("courriel", "Reçus par courriel"),
    ];
    view! {
        <Title text="Pièces entrantes"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Pièces entrantes".to_string()
            sous_titre="Les factures reçues : dépôt, lecture proposée, validation par une personne, puis rapprochement.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || a_un(&moteur.get(), &SAISIE).then(|| view! { <Deposer ecriture=ecriture/> })}
        {move || if a_un(&moteur.get(), &LECTURE) {
            view! {
                <Segmente nom="pie-section" legende="Section" options=options.clone() valeur=section/>
                {move || if section.get() == "exactitude" {
                    view! { <Exactitude/> }.into_any()
                } else if section.get() == "courriel" {
                    view! { <Courriels ecriture=ecriture version=version choisie=choisie/> }.into_any()
                } else {
                    view! { <Liste section=section recherche=recherche version=version choisie=choisie/> }.into_any()
                }}
                {move || choisie.get().map(|id| view! { <Fiche id=id version=version ecriture=ecriture choisie=choisie/> })}
            }.into_any()
        } else {
            view! { <p role="status">"Les pièces entrantes sont réservées aux personnes qui déposent, gèrent ou valident les factures fournisseurs."</p> }.into_any()
        }}
    }
}

#[component]
fn Deposer(ecriture: Ecriture) -> impl IntoView {
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let type_piece = RwSignal::new("facture".to_string());
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let types = vec![
        ("facture".to_string(), "Facture ou avoir".to_string()),
        (
            "releve".to_string(),
            "Relevé (classé sans écriture)".to_string(),
        ),
        (
            "autre".to_string(),
            "Autre pièce (classée sans écriture)".to_string(),
        ),
    ];
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => fichier.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    fichier.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let deposer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fichier.get_untracked() else {
            erreur.set(Some(
                "Choisissez d'abord un fichier (PDF, photo ou facture électronique XML).".into(),
            ));
            return;
        };
        let t = type_piece.get_untracked();
        erreur.set(None);
        if let Some(input) = champ.get_untracked() {
            input.set_value("");
        }
        fichier.set(None);
        ecriture.lancer(async move {
            let p = session::client().pie_deposer(&f.nom, &f.octets, "web", &t, None).await?;
            Ok(match p.etat.as_str() {
                "quarantaine" => format!("Pièce {} refusée par l'antivirus : mise en quarantaine, elle n'est pas lue.", p.numero),
                "classee" => format!("Pièce {} classée sans écriture.", p.numero),
                _ if p.mime == "application/xml" => format!("Facture électronique {} lue sans lecture d'image : les champs sont à confirmer.", p.numero),
                _ if p.texte_natif => format!("Pièce {} déposée : la lecture est proposée, à valider.", p.numero),
                _ if p.texte_ocr => format!("Pièce {} déposée : le scan a été lu, vérifiez chaque champ avant de valider.", p.numero),
                _ => format!("Pièce {} déposée : aucun texte lisible (scan ou photo), saisissez la facture à la main.", p.numero),
            })
        });
    };
    view! {
        <section aria-labelledby="pie-depot">
            <h2 id="pie-depot" class="vs-section-titre">"Déposer une pièce"</h2>
            <form on:submit=deposer>
                <p class="texte-attenue">"PDF, PNG, JPEG, WebP ou facture électronique XML (UBL, CII). Le fichier est analysé par l'antivirus avant tout enregistrement ; l'original est conservé tel quel. Un même fichier ne se dépose qu'une fois."</p>
                <label for="pie-fichier">"Fichier"</label>
                <input id="pie-fichier" type="file" accept="application/pdf,image/png,image/jpeg,image/webp,.xml,application/xml,text/xml" node_ref=champ on:change=choisir/>
                <Selection id="pie-type" libelle="Nature de la pièce" valeur=type_piece options=types/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Déposer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Liste(
    section: RwSignal<String>,
    recherche: RwSignal<String>,
    version: RwSignal<u32>,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let f = FiltrePieces {
            etat: Some(section.get()),
            type_piece: None,
            q: Some(recherche.get()),
        };
        async move { session::client().pie_pieces(&f).await }
    });
    view! {
        <section aria-labelledby="pie-liste">
            <h2 id="pie-liste" class="vs-section-titre">"Pièces"</h2>
            <ChampTexte id="pie-q" libelle="Rechercher dans le texte des pièces" valeur=recherche/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des pièces…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune pièce" message="Déposez une facture reçue, ou changez la section ou la recherche."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! { <LignePiece p=p choisie=choisie/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LignePiece(p: PieceEntranteDto, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = p.id;
    let texte = phrase_piece(&p);
    let ton = ton_etat(&p.etat);
    let libelle = format!("Ouvrir la pièce {}", p.numero);
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <Badge libelle=libelle_etat_piece(&p.etat) ton=ton/>
            <Bouton variante=Variante::Secondaire libelle_accessible=libelle on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
        </li>
    }
}

#[component]
fn Exactitude() -> impl IntoView {
    let r = LocalResource::new(|| async { session::client().pie_exactitude().await });
    view! {
        <section aria-labelledby="pie-exactitude">
            <h2 id="pie-exactitude" class="vs-section-titre">"Exactitude de la lecture"</h2>
            <p class="texte-attenue">"Pour chaque fournisseur, ce que la machine avait lu juste au moment où une personne a validé. Plus un fournisseur est validé, mieux ses factures sont lues."</p>
            {move || match r.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <p role="alert">{message_section("Exactitude", &e)}</p> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Pas encore de validation" message="Les statistiques apparaissent après la première validation."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.iter().map(|e| view! { <li>{phrase_exactitude(e)}</li> }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(
    id: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pie_detail(id).await }
    });
    view! {
        <section aria-labelledby="pie-fiche">
            <h2 id="pie-fiche" class="vs-section-titre">"Pièce"</h2>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisie.set(None))>"Fermer"</Bouton>
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la pièce…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p role="alert">"Cette pièce n'est pas accessible avec vos droits."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Detail d=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Detail(d: PieceDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let p = d.piece.clone();
    let id = p.id;
    let zone = RwSignal::new(None::<(i32, i32, i32)>);
    let non_validable = motif_non_validable(&p);
    let peut_saisir = move || a_un(&moteur.get(), &SAISIE);
    let entete = phrase_piece(&p);
    let detail_depot = format!(
        "{} · {} · {} page{} · empreinte {}…",
        libelle_canal(&p.canal),
        p.mime,
        p.nb_pages,
        if p.nb_pages > 1 { "s" } else { "" },
        p.sha256.chars().take(12).collect::<String>()
    );
    let neutralises = p.neutralises.clone();
    let quarantaine = p.quarantaine_motif.clone();
    let sans_texte =
        !p.texte_natif && !p.texte_ocr && p.etat == "a_valider" && p.mime != "application/xml";
    let lu_sur_scan = p.texte_ocr && p.etat == "a_valider";
    let controles = d.controles.clone();
    let champs = d.champs.clone();
    let pages = d.pages.clone();
    let validees = d.validees.clone();
    let consultable = p.etat != "quarantaine" && p.mime != "application/xml";
    view! {
        <p>{entete}</p>
        <p class="texte-attenue">{detail_depot}</p>
        {quarantaine.map(|m| view! { <Alerte niveau=Niveau::Erreur titre="En quarantaine">{m}</Alerte> })}
        {neutralises.map(|n| view! { <Alerte niveau=Niveau::Info titre="Document désarmé">{format!("Éléments actifs neutralisés dans la copie affichée : {n}.")}</Alerte> })}
        {sans_texte.then(|| view! { <Alerte niveau=Niveau::Info titre="Aucun texte lisible">"Ce document est un scan ou une photo et rien n'y a été reconnu. Saisissez la facture à la main d'après le document."</Alerte> })}
        {lu_sur_scan.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Lu sur un scan">"La reconnaissance de caractères peut se tromper sur un chiffre : comparez chaque champ avec le document."</Alerte>
        })}
        {controles.into_iter().map(|c| {
            let niveau = match c.gravite.as_str() {
                "fraude" => Niveau::Erreur,
                "alerte" => Niveau::Avertissement,
                _ => Niveau::Info,
            };
            let titre = if c.gravite == "fraude" { "Fraude possible" } else if c.gravite == "alerte" { "À vérifier" } else { "Information" };
            view! { <Alerte niveau=niveau titre=titre>{c.message}</Alerte> }
        }).collect_view()}
        <div class="pie-colonnes">
            <section aria-labelledby="pie-doc" class="pie-couche">
                <h3 id="pie-doc">"Le document"</h3>
                {consultable.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let lien = session::client().pie_lien(id).await?;
                            ouvrir_adresse(&session::client().adresse_signee(&lien.url)).map_err(ApiError::Invalide)?;
                            Ok("Document ouvert : le lien expire dans quelques minutes.".to_string())
                        });
                    })>"Ouvrir le document (copie désarmée)"</Bouton>
                })}
                <Pages pages=pages zone=zone/>
            </section>
            <section aria-labelledby="pie-champs" class="pie-couche">
                <h3 id="pie-champs">"Ce que la machine a lu"</h3>
                <p class="texte-attenue">"Propositions seulement : rien n'est validé tant qu'une personne ne l'a pas fait."</p>
                <ChampsLus champs=champs.clone() zone=zone/>
                {(!validees.is_empty()).then(|| view! {
                    <h3>"Validé par une personne"</h3>
                    <ul>{validees.iter().map(|v| {
                        let l = format!("{} : {}{}", libelle_champ(&v.champ), valeur_affichee(&v.champ, &v.valeur), if v.propose_par_machine && !v.identique_machine { " (corrigé : la machine avait lu autre chose)" } else { "" });
                        view! { <li>{l}</li> }
                    }).collect_view()}</ul>
                })}
            </section>
        </div>
        {match non_validable {
            Some(m) => view! { <p role="status">{m}</p> }.into_any(),
            None => view! {
                {move || peut_saisir().then(|| view! { <Validation d=d.clone() ecriture=ecriture/> })}
            }.into_any(),
        }}
    }
}

#[component]
fn Pages(
    pages: Vec<ent_types::comptabilite_pieces::PageTexteDto>,
    zone: RwSignal<Option<(i32, i32, i32)>>,
) -> impl IntoView {
    if pages.is_empty() {
        return view! { <p class="texte-attenue">"Aucun texte extrait de ce document."</p> }
            .into_any();
    }
    view! {
        <div class="pie-texte" role="region" aria-label="Texte du document">
            {pages.into_iter().map(|p| {
                let numero = p.page;
                let texte = p.texte;
                view! {
                    <h4>{format!("Page {numero}")}</h4>
                    {move || {
                        let (a, z, b) = match zone.get() {
                            Some((pg, d, f)) if pg == numero => decouper_zone(&texte, d, f),
                            _ => (texte.clone(), String::new(), String::new()),
                        };
                        view! { <pre class="pie-pre">{a}<mark>{z}</mark>{b}</pre> }
                    }}
                }
            }).collect_view()}
        </div>
    }
    .into_any()
}

#[component]
fn ChampsLus(champs: Vec<ChampLuDto>, zone: RwSignal<Option<(i32, i32, i32)>>) -> impl IntoView {
    if champs.is_empty() {
        return view! { <p class="texte-attenue">"Rien de lisible n'a été reconnu."</p> }
            .into_any();
    }
    view! {
        <ul class="pie-champs">
            {champs.into_iter().map(|c| {
                let z = match (c.page, c.debut, c.fin) {
                    (Some(p), Some(d), Some(f)) => Some((p, d, f)),
                    _ => None,
                };
                let valeur = valeur_affichee(&c.champ, &c.valeur);
                let provenance = format!("{}, confiance {}", libelle_source(&c.source), niveau_confiance(c.confiance));
                let ton = if c.confiance >= 800 { TonEtat::Ok } else if c.confiance >= 600 { TonEtat::Info } else { TonEtat::Avertissement };
                let etiquette = libelle_champ(&c.champ);
                view! {
                    <li>
                        <strong>{etiquette}</strong>" : "{valeur}" "<Badge libelle=provenance ton=ton/>
                        {z.map(|z| view! {
                            <Bouton variante=Variante::Discret libelle_accessible=format!("Voir « {etiquette} » dans le document") on_click=Callback::new(move |_| zone.set(Some(z)))>"Voir dans le document"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn Validation(d: PieceDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.piece.id;
    let pre = prefill(&d.champs);
    let fournisseur = RwSignal::new(
        d.piece
            .fournisseur_id
            .map(|u| u.to_string())
            .unwrap_or_default(),
    );
    let reference = RwSignal::new(pre.reference.clone());
    let jour_facture = RwSignal::new(pre.date_facture.clone());
    let echeance = RwSignal::new(pre.echeance.clone());
    let iban = RwSignal::new(String::new());
    let lignes = Lignes::nouveau();
    if let Some(l) = lignes.champs.get_untracked().first() {
        l.designation.set(if pre.reference.is_empty() {
            String::new()
        } else {
            format!("Facture {}", pre.reference)
        });
        l.prix_ht.set(pre.prix_ht.clone());
        l.tva.set(pre.tva.clone());
    }
    let proposes = confirmables(&d.champs);
    let coches: Vec<RwSignal<bool>> = proposes.iter().map(|_| RwSignal::new(false)).collect();
    let type_classe = RwSignal::new("releve".to_string());
    let erreur = RwSignal::new(None::<String>);
    let fournisseurs = LocalResource::new(|| async {
        session::client().cg_fournisseurs(Some("actif"), None).await
    });
    let classes = vec![
        ("releve".to_string(), "Relevé".to_string()),
        ("autre".to_string(), "Autre pièce".to_string()),
    ];
    let proposes_valid = proposes.clone();
    let coches_valid = coches.clone();
    view! {
        <section aria-labelledby="pie-valider">
            <h3 id="pie-valider" class="vs-section-titre">"Valider : saisir la facture"</h3>
            <p class="texte-attenue">"Les zones sont préremplies d'après la lecture ; relisez-les avec le document. La facture suit ensuite les règles habituelles (doublon, IBAN, rapprochement). L'IBAN imprimé est comparé à l'IBAN validé du fournisseur et ne sert jamais à payer."</p>
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(fournisseurs.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|f| (f.id.to_string(), format!("{} · {}", f.numero, f.raison_sociale))))
                    .collect();
                view! { <Selection id="pie-fournisseur" libelle="Fournisseur" valeur=fournisseur options=options requis=true/> }
            }}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let f = Uuid::parse_str(&fournisseur.get_untracked()).ok();
                ecriture.lancer(async move {
                    session::client().pie_relire(id, f).await?;
                    Ok("Pièce relue : les habitudes de ce fournisseur ont été appliquées.".to_string())
                });
            })>"Relire avec ce fournisseur"</Bouton>
            <ChampTexte id="pie-ref" libelle="Référence portée par la facture" valeur=reference requis=true/>
            <ChampTexte id="pie-date" libelle="Date de la facture" valeur=jour_facture genre="date" requis=true/>
            <ChampTexte id="pie-echeance" libelle="Échéance (vide : conditions du fournisseur)" valeur=echeance genre="date"/>
            <ChampTexte id="pie-iban" libelle="IBAN imprimé sur la facture (comparé, jamais utilisé pour payer)" valeur=iban autocomplete="off"/>
            <EditeurLignes prefixe="pie-l" lignes=lignes/>
            {(!proposes.is_empty()).then(|| view! {
                <fieldset>
                    <legend>"Confirmer aussi ces valeurs lues"</legend>
                    {proposes.iter().zip(coches.iter()).enumerate().map(|(i, (c, coche))| {
                        let l = format!("{} : {}", libelle_champ(&c.champ), valeur_affichee(&c.champ, &c.valeur));
                        view! { <Case id=format!("pie-conf-{i}") libelle=l coche=*coche/> }
                    }).collect_view()}
                </fieldset>
            })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_facture_piece(
                    &fournisseur.get_untracked(), &reference.get_untracked(), &jour_facture.get_untracked(), &echeance.get_untracked(),
                    &iban.get_untracked(), &lignes.saisies_sans_suivi(),
                ) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(facture) => {
                        erreur.set(None);
                        iban.set(String::new());
                        let etats: Vec<bool> = coches_valid.iter().map(|c| c.get_untracked()).collect();
                        let corps = composer_validation(facture, &proposes_valid, &etats);
                        ecriture.lancer(async move {
                            let f = session::client().pie_valider(id, &corps).await?.facture;
                            Ok(match f.blocage_detail {
                                Some(b) => format!("Pièce validée, facture {} créée mais bloquée : {b}", f.numero),
                                None => format!("Pièce validée : facture {} créée.", f.numero),
                            })
                        });
                    }
                }
            })>"Valider et créer la facture"</Bouton>
        </section>
        <section aria-labelledby="pie-autres">
            <h3 id="pie-autres" class="vs-section-titre">"Autres suites"</h3>
            <details class="ach-action">
                <summary>"Classer sans écriture"</summary>
                <Selection id="pie-classe" libelle="Nature" valeur=type_classe options=classes/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = type_classe.get_untracked();
                    ecriture.lancer(async move {
                        session::client().pie_classer(id, &t).await?;
                        Ok("Pièce classée sans écriture.".to_string())
                    });
                })>"Classer"</Bouton>
            </details>
            <ActionMotif id="pie-rejet" libelle="Rejeter la pièce" aide="Motif du rejet (3 caractères au moins)" variante=Variante::Danger ecriture=ecriture on_valider=Callback::new(move |m: String| {
                ecriture.lancer(async move {
                    session::client().pie_rejeter(id, &m).await?;
                    Ok("Pièce rejetée.".to_string())
                });
            })/>
        </section>
    }
}
