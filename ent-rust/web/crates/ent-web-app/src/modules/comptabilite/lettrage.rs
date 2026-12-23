//! Lettrage, balance du cabinet et dossier de révision (socle 48, lot CG9b).
//! L'écran n'ajoute aucune règle : droits `comptabilite.*`, équilibre du lettrage, ligne déjà lettrée, séparation préparateur / réviseur
//! et immuabilité sont ceux du serveur. Un tiers se désigne par son numéro (jamais un nom de famille, R-CG21) ; montants en centimes.

use chrono::NaiveDate;
use ent_types::comptabilite::{
    AnnulerBalanceCabinetBody, DelettrerBody, EcartCabinetDto, ImporterBalanceCabinetBody,
    JustifierEcartBody, LettrageAutoBody, LettrageDto, LettrerBody, LigneLettrableDto,
    PreparerRevisionBody, PropositionLettrageDto, RevisionCompteDto, VisaRevisionBody,
};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// « 05/10/2026 · AC · n° 3 · FA-1 · débit 100,00 € · lettre A ».
pub fn phrase_ligne(l: &LigneLettrableDto) -> String {
    let sens = if l.debit_centimes > 0 {
        format!("débit {}", euros(l.debit_centimes))
    } else {
        format!("crédit {}", euros(l.credit_centimes))
    };
    let mut p = format!(
        "{} · {}",
        l.date_ecriture.format("%d/%m/%Y"),
        l.journal_code
    );
    if let Some(n) = l.ecriture_numero {
        p.push_str(&format!(" · n° {n}"));
    }
    p.push_str(&format!(
        " · {}",
        l.piece_ref.as_deref().unwrap_or("sans pièce")
    ));
    if let Some(t) = &l.tiers_numero {
        p.push_str(&format!(" · {t}"));
    }
    if let Some(n) = &l.tiers_nom {
        p.push_str(&format!(" ({n})"));
    }
    p.push_str(&format!(" · {sens}"));
    if let Some(c) = &l.lettrage_code {
        p.push_str(&format!(" · lettre {c}"));
    }
    p
}

/// « Lettre A (manuel) : 2 lignes, 100,00 € — délettré : erreur de rapprochement ».
pub fn phrase_lot(g: &LettrageDto) -> String {
    let mode = if g.mode == "automatique" {
        match g.regle.as_deref() {
            Some("piece") => "automatique, règle de la pièce",
            _ => "automatique, règle du montant",
        }
    } else {
        "manuel"
    };
    let mut p = format!(
        "Lettre {} ({mode}) sur {}{} : {} lignes, {}",
        g.code,
        g.compte_numero,
        g.tiers_numero
            .as_deref()
            .map(|t| format!(" {t}"))
            .unwrap_or_default(),
        g.nb_lignes,
        euros(g.montant_centimes)
    );
    if let Some(m) = &g.delettre_motif {
        p.push_str(&format!(" — délettré : {m}"));
    }
    p
}

pub fn phrase_proposition(p: &PropositionLettrageDto) -> String {
    let regle = if p.regle == "piece" {
        "même pièce"
    } else {
        "montants égaux"
    };
    format!(
        "{}{} : {} lignes, {} ({regle})",
        p.compte_numero,
        p.tiers_numero
            .as_deref()
            .map(|t| format!(" {t}"))
            .unwrap_or_default(),
        p.ligne_ids.len(),
        euros(p.montant_centimes)
    )
}

pub fn libelle_statut_ecart(s: &str) -> &'static str {
    match s {
        "concordant" => "concorde",
        "ecart" => "écart",
        "absent_scolia" => "absent de ScolIA",
        "absent_cabinet" => "absent du cabinet",
        _ => "statut inconnu",
    }
}

/// « 411000 Clients : cabinet 25,00 €, ScolIA 20,00 €, écart -5,00 € (écart) — justifié : règlement en transit ».
pub fn phrase_ecart(e: &EcartCabinetDto) -> String {
    let mut p = format!(
        "{}{} : cabinet {}, ScolIA {}, écart {} ({})",
        e.compte_numero,
        e.libelle
            .as_deref()
            .map(|l| format!(" {l}"))
            .unwrap_or_default(),
        euros(e.cabinet_solde_centimes),
        euros(e.scolia_solde_centimes),
        euros(e.ecart_centimes),
        libelle_statut_ecart(&e.statut)
    );
    if let Some(j) = &e.justification {
        p.push_str(&format!(" — justifié : {j}"));
    } else if e.statut != "concordant" {
        p.push_str(" — à justifier");
    }
    p
}

pub fn libelle_statut_revision(s: &str) -> &'static str {
    match s {
        "prepare" => "préparé, à revoir par une autre personne",
        "revu" => "revu",
        _ => "à revoir",
    }
}

/// « 411000 Clients : 4 lignes, solde 20,00 €, 0 sans pièce, 2 non lettrées, écart cabinet 0,00 € — revu ».
pub fn phrase_revision(r: &RevisionCompteDto) -> String {
    let mut p = format!(
        "{} {} : {} lignes, solde {}, {} sans pièce, {} non lettrées",
        r.compte_numero,
        r.compte_libelle,
        r.nb_lignes,
        euros(r.solde_centimes),
        r.nb_lignes_sans_piece,
        r.nb_lignes_non_lettrees
    );
    if let Some(e) = r.ecart_cabinet_centimes {
        p.push_str(&format!(", écart cabinet {}", euros(e)));
    }
    p.push_str(&format!(" — {}", libelle_statut_revision(&r.statut)));
    p
}

pub fn composer_lettrer(ids: Vec<Uuid>) -> Result<LettrerBody, String> {
    if ids.len() < 2 {
        return Err("Cochez au moins deux lignes (un débit et un crédit de même total).".into());
    }
    Ok(LettrerBody { ligne_ids: ids })
}

pub fn composer_motif(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if !(3..=300).contains(&m.chars().count()) {
        return Err("Motif obligatoire : 3 à 300 caractères.".into());
    }
    Ok(m.to_string())
}

pub fn composer_import(
    exercice: &str,
    date: &str,
    source: &str,
    csv: &str,
) -> Result<ImporterBalanceCabinetBody, String> {
    let exercice_id =
        Uuid::parse_str(exercice).map_err(|_| "Choisissez un exercice.".to_string())?;
    let date_balance = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de la balance obligatoire.".to_string())?;
    let source = source.trim();
    if source.is_empty() || source.chars().count() > 120 {
        return Err(
            "Source : 1 à 120 caractères (par exemple « Cabinet, balance de septembre »).".into(),
        );
    }
    if csv.trim().is_empty() {
        return Err(
            "Collez la balance : un compte par ligne, « compte;libellé;débit;crédit ».".into(),
        );
    }
    Ok(ImporterBalanceCabinetBody {
        exercice_id,
        date_balance,
        source: source.to_string(),
        csv: Some(csv.to_string()),
        lignes: Vec::new(),
    })
}

pub fn composer_justification(compte: &str, texte: &str) -> Result<JustifierEcartBody, String> {
    let c = compte.trim();
    let t = texte.trim();
    if c.is_empty() || !c.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Compte : son numéro.".into());
    }
    if !(3..=500).contains(&t.chars().count()) {
        return Err("Justification : 3 à 500 caractères.".into());
    }
    Ok(JustifierEcartBody {
        compte_numero: c.to_string(),
        justification: t.to_string(),
    })
}

#[component]
pub fn Lettrage(rev: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let compte = RwSignal::new(String::new());
    let tiers = RwSignal::new(String::new());
    let etat = RwSignal::new("non_lettrees".to_string());
    let filtre = RwSignal::new(None::<(String, String, String)>);
    let erreur = RwSignal::new(None::<String>);
    let motif = RwSignal::new(String::new());
    let propositions = RwSignal::new(Vec::<PropositionLettrageDto>::new());
    let lignes = LocalResource::new(move || {
        let (f, _) = (filtre.get(), rev.get());
        async move {
            match f {
                Some((c, t, e)) => {
                    session::client()
                        .cg_lignes_lettrables(&c, Some(&t), &e)
                        .await
                }
                None => Ok(Vec::new()),
            }
        }
    });
    let lots = LocalResource::new(move || {
        let (f, _) = (filtre.get(), rev.get());
        async move {
            session::client()
                .cg_lettrages(f.as_ref().map(|x| x.0.as_str()), false)
                .await
        }
    });
    view! {
        <section aria-labelledby="cg-lettrage">
            <h2 id="cg-lettrage" class="vs-section-titre">"Lettrage"</h2>
            <p class="texte-attenue">"Lettrer, c'est réunir sur un compte de tiers les lignes qui se soldent : un débit et un crédit de même total. Le lettrage ne modifie aucune écriture validée ; un délettrage est motivé et reste tracé."</p>
            {move || moteur.get().a("comptabilite.lire").then(|| view! {
                <ChampTexte id="cg-let-compte" libelle="Compte (par exemple 411000)" valeur=compte/>
                <ChampTexte id="cg-let-tiers" libelle="Numéro de tiers (facultatif)" valeur=tiers/>
                <Selection id="cg-let-etat" libelle="Lignes à afficher" valeur=etat options=vec![
                    ("non_lettrees".to_string(), "Non lettrées".to_string()),
                    ("lettrees".to_string(), "Lettrées".to_string()),
                    ("toutes".to_string(), "Toutes".to_string()),
                ]/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let c = compte.get_untracked().trim().to_string();
                    if c.is_empty() || !c.bytes().all(|b| b.is_ascii_digit()) {
                        erreur.set(Some("Compte : son numéro.".into()));
                    } else {
                        erreur.set(None);
                        filtre.set(Some((c, tiers.get_untracked().trim().to_string(), etat.get_untracked())));
                    }
                })>"Afficher les lignes"</Bouton>
                {move || match lignes.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des lignes…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune ligne à afficher (choisissez un compte)."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let cases: Vec<(Uuid, RwSignal<bool>)> = l.iter().map(|x| (x.ligne_id, RwSignal::new(false))).collect();
                        let pour_lettrer = cases.clone();
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().zip(cases.iter()).enumerate().map(|(i, (x, (_, coche)))| view! {
                                    <li class="voy-ligne">
                                        <Case id=format!("cg-let-ligne-{i}") libelle=phrase_ligne(x) coche=*coche/>
                                    </li>
                                }).collect_view()}
                            </ul>
                            {move || moteur.get().a("comptabilite.saisir").then({
                                let cases = pour_lettrer.clone();
                                move || view! {
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let ids: Vec<Uuid> = cases.iter().filter(|(_, c)| c.get_untracked()).map(|(i, _)| *i).collect();
                                        match composer_lettrer(ids) {
                                            Err(m) => erreur.set(Some(m)),
                                            Ok(b) => {
                                                erreur.set(None);
                                                ecriture.lancer(async move {
                                                    let g = session::client().cg_lettrer(&b).await?;
                                                    Ok(format!("Lettre {} posée.", g.code))
                                                })
                                            }
                                        }
                                    })>"Lettrer la sélection"</Bouton>
                                }
                            })}
                        }.into_any()
                    }
                }}
                {move || moteur.get().a("comptabilite.saisir").then(|| view! {
                    <h3>"Lettrage automatique"</h3>
                    <p class="texte-attenue">"Le serveur propose d'abord : les lignes d'une même pièce qui s'équilibrent, puis un débit et un crédit de montants égaux. Rien n'est lettré avant votre accord."</p>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let c = compte.get_untracked().trim().to_string();
                        let b = LettrageAutoBody { compte_numero: (!c.is_empty()).then_some(c), appliquer: false };
                        leptos::task::spawn_local(async move {
                            match session::client().cg_lettrage_auto(&b).await {
                                Ok(r) => { propositions.set(r.propositions); erreur.set(None) }
                                Err(e) => erreur.set(Some(e.to_string())),
                            }
                        });
                    })>"Proposer"</Bouton>
                    {move || {
                        let p = propositions.get();
                        (!p.is_empty()).then(|| view! {
                            <ul class="voy-liste voy-liste--simple">
                                {p.iter().map(|x| view! { <li class="voy-ligne">{phrase_proposition(x)}</li> }).collect_view()}
                            </ul>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let c = compte.get_untracked().trim().to_string();
                                let b = LettrageAutoBody { compte_numero: (!c.is_empty()).then_some(c), appliquer: true };
                                propositions.set(Vec::new());
                                ecriture.lancer(async move {
                                    let r = session::client().cg_lettrage_auto(&b).await?;
                                    Ok(format!("{} lettrage(s) posé(s).", r.lettrages.len()))
                                })
                            })>"Appliquer ces lettrages"</Bouton>
                        })
                    }}
                })}
                <h3>"Lettrages posés"</h3>
                {move || match lots.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des lettrages…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun lettrage posé."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|g| {
                                let id = g.id;
                                view! {
                                    <li class="voy-ligne">
                                        {phrase_lot(&g)}
                                        {move || moteur.get().a("comptabilite.valider").then(|| view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                match composer_motif(&motif.get_untracked()) {
                                                    Err(m) => erreur.set(Some(m)),
                                                    Ok(m) => {
                                                        erreur.set(None);
                                                        ecriture.lancer(async move {
                                                            session::client().cg_delettrer(id, &DelettrerBody { motif: m }).await?;
                                                            Ok("Lettrage défait.".to_string())
                                                        })
                                                    }
                                                }
                                            })>"Délettrer"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {move || moteur.get().a("comptabilite.valider").then(|| view! {
                            <ChampTexte id="cg-let-motif" libelle="Motif du délettrage (obligatoire)" valeur=motif/>
                        })}
                    }.into_any(),
                }}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[component]
pub fn BalanceCabinet(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let date = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let csv = RwSignal::new(String::new());
    let choisie = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let balances = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_balances_cabinet(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let ecarts = LocalResource::new(move || {
        let (b, _) = (choisie.get(), rev.get());
        async move {
            match Uuid::parse_str(&b) {
                Ok(id) => session::client()
                    .cg_rapprochement_cabinet(id)
                    .await
                    .map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="cg-cabinet">
            <h2 id="cg-cabinet" class="vs-section-titre">"Rapprochement avec la balance du cabinet"</h2>
            <p class="texte-attenue">"Importez la balance fournie par le cabinet à une date : ScolIA la compare, compte par compte, à sa propre balance à la même date. Chaque écart se justifie ; un import erroné s'annule sans disparaître."</p>
            {move || moteur.get().a("comptabilite.lire").then(|| view! {
                {move || match balances.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des balances…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| balances.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune balance importée pour cet exercice."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.iter().map(|b| (b.id.to_string(), format!("{} · {} · {} comptes{}", b.date_balance.format("%d/%m/%Y"), b.source, b.nb_comptes, if b.annulee_le.is_some() { " · annulée" } else { "" }))).collect();
                        view! { <Selection id="cg-cabinet-choix" libelle="Balance à comparer" valeur=choisie options=options/> }.into_any()
                    }
                }}
                {move || match ecarts.get() {
                    Some(Ok(Some(r))) => {
                        let id = r.balance.id;
                        let annulee = r.balance.annulee_le.is_some();
                        view! {
                            <p>{format!("{} écart(s), dont {} à justifier.{}", r.nb_ecarts, r.nb_ecarts_non_justifies, if annulee { " Balance annulée." } else { "" })}</p>
                            <ul class="voy-liste voy-liste--simple">
                                {r.comptes.iter().map(|e| view! { <li class="voy-ligne">{phrase_ecart(e)}</li> }).collect_view()}
                            </ul>
                            {(!annulee && moteur.get().a("comptabilite.saisir")).then(|| view! {
                                <ChampTexte id="cg-cabinet-compte" libelle="Compte à justifier" valeur=compte/>
                                <ChampTexte id="cg-cabinet-texte" libelle="Justification de l'écart" valeur=texte/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_justification(&compte.get_untracked(), &texte.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_justifier_ecart(id, &b).await?;
                                                Ok("Justification enregistrée.".to_string())
                                            })
                                        }
                                    }
                                })>"Justifier l'écart"</Bouton>
                            })}
                            {(!annulee && moteur.get().a("comptabilite.valider")).then(|| view! {
                                <ChampTexte id="cg-cabinet-motif" libelle="Motif de l'annulation de cet import" valeur=motif/>
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_motif(&motif.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(m) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_annuler_balance_cabinet(id, &AnnulerBalanceCabinetBody { motif: m }).await?;
                                                Ok("Import annulé.".to_string())
                                            })
                                        }
                                    }
                                })>"Annuler cet import"</Bouton>
                            })}
                        }.into_any()
                    }
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/> }.into_any(),
                    _ => ().into_any(),
                }}
                {move || moteur.get().a("comptabilite.valider").then(|| view! {
                    <h3>"Importer une balance"</h3>
                    <ChampTexte id="cg-cabinet-date" libelle="Date de la balance" valeur=date genre="date"/>
                    <ChampTexte id="cg-cabinet-source" libelle="Source (par exemple « Cabinet, balance de septembre »)" valeur=source/>
                    <ZoneTexte id="cg-cabinet-csv" libelle="Balance : un compte par ligne, « compte;libellé;débit;crédit »" valeur=csv/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_import(&exercice.get_untracked(), &date.get_untracked(), &source.get_untracked(), &csv.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_importer_balance_cabinet(&b).await?;
                                    Ok("Balance importée.".to_string())
                                })
                            }
                        }
                    })>"Importer la balance"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[component]
pub fn DossierRevision(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let compte = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let dossier = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_dossier_revision(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="cg-revision">
            <h2 id="cg-revision" class="vs-section-titre">"Dossier de révision"</h2>
            <p class="texte-attenue">"Un compte se prépare, puis une autre personne le revoit. Le visa tombe si le compte a bougé entre les deux."</p>
            {move || moteur.get().a("comptabilite.lire").then(|| view! {
                {move || match dossier.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement du dossier…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(d))) => view! {
                        <p>{format!("{} compte(s) mouvementé(s), {} revu(s).", d.nb_comptes, d.nb_revus)}</p>
                        <ul class="voy-liste voy-liste--simple">
                            {d.comptes.iter().map(|r| view! { <li class="voy-ligne">{phrase_revision(r)}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                <ChampTexte id="cg-rev-compte" libelle="Compte" valeur=compte/>
                {move || moteur.get().a("comptabilite.saisir").then(|| view! {
                    <ChampTexte id="cg-rev-commentaire" libelle="Commentaire de préparation (facultatif)" valeur=commentaire/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (ex, c) = (exercice.get_untracked(), compte.get_untracked());
                        match Uuid::parse_str(&ex) {
                            Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                            Ok(exercice_id) if !c.trim().is_empty() => {
                                erreur.set(None);
                                let com = commentaire.get_untracked();
                                let b = PreparerRevisionBody { exercice_id, compte_numero: c.trim().to_string(), commentaire: (!com.trim().is_empty()).then(|| com.trim().to_string()) };
                                ecriture.lancer(async move {
                                    session::client().cg_preparer_revision(&b).await?;
                                    Ok("Compte préparé.".to_string())
                                })
                            }
                            Ok(_) => erreur.set(Some("Compte : son numéro.".into())),
                        }
                    })>"Préparer ce compte"</Bouton>
                })}
                {move || moteur.get().a("comptabilite.valider").then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (ex, c) = (exercice.get_untracked(), compte.get_untracked());
                        match Uuid::parse_str(&ex) {
                            Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                            Ok(exercice_id) if !c.trim().is_empty() => {
                                erreur.set(None);
                                let b = VisaRevisionBody { exercice_id, compte_numero: c.trim().to_string() };
                                ecriture.lancer(async move {
                                    session::client().cg_viser_revision(&b).await?;
                                    Ok("Compte revu.".to_string())
                                })
                            }
                            Ok(_) => erreur.set(Some("Compte : son numéro.".into())),
                        }
                    })>"Revoir ce compte (visa)"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn ligne(debit: i64, credit: i64, code: Option<&str>) -> LigneLettrableDto {
        LigneLettrableDto {
            ligne_id: Uuid::nil(),
            ecriture_id: Uuid::nil(),
            ecriture_numero: Some(3),
            journal_code: "AC".into(),
            date_ecriture: NaiveDate::from_ymd_opt(2026, 10, 5).unwrap(),
            piece_ref: Some("FA-1".into()),
            libelle: None,
            compte_numero: "411000".into(),
            tiers_numero: Some("C000123".into()),
            tiers_nom: None,
            debit_centimes: debit,
            credit_centimes: credit,
            echeance: None,
            lettrage_code: code.map(str::to_string),
        }
    }

    #[test]
    fn phrase_d_une_ligne() {
        let p = phrase_ligne(&ligne(10_000, 0, Some("A")));
        assert_eq!(
            p,
            "05/10/2026 · AC · n° 3 · FA-1 · C000123 · débit 100,00 € · lettre A"
        );
        assert!(phrase_ligne(&ligne(0, 5_000, None)).contains("crédit 50,00 €"));
        let mut sans = ligne(0, 5_000, None);
        sans.piece_ref = None;
        assert!(phrase_ligne(&sans).contains("sans pièce"));
    }

    #[test]
    fn phrase_d_un_lot() {
        let g = LettrageDto {
            id: Uuid::nil(),
            code: "A".into(),
            compte_numero: "411000".into(),
            tiers_numero: Some("C000123".into()),
            mode: "automatique".into(),
            regle: Some("piece".into()),
            nb_lignes: 3,
            montant_centimes: 10_000,
            lettre_le: Utc.with_ymd_and_hms(2026, 10, 20, 9, 0, 0).unwrap(),
            delettre_le: None,
            delettre_motif: Some("erreur".into()),
        };
        let p = phrase_lot(&g);
        assert!(
            p.contains("règle de la pièce")
                && p.contains("3 lignes, 100,00 €")
                && p.contains("délettré : erreur"),
            "{p}"
        );
    }

    #[test]
    fn phrase_d_un_ecart() {
        let e = EcartCabinetDto {
            compte_numero: "411000".into(),
            libelle: Some("Clients".into()),
            cabinet_solde_centimes: 2_500,
            scolia_solde_centimes: 2_000,
            ecart_centimes: -500,
            statut: "ecart".into(),
            justification: None,
        };
        let p = phrase_ecart(&e);
        assert!(
            p.contains("cabinet 25,00 €") && p.contains("à justifier") && p.contains("(écart)"),
            "{p}"
        );
        let j = EcartCabinetDto {
            justification: Some("en transit".into()),
            ..e.clone()
        };
        assert!(phrase_ecart(&j).contains("justifié : en transit"));
        let ok = EcartCabinetDto {
            statut: "concordant".into(),
            ecart_centimes: 0,
            ..e
        };
        assert!(!phrase_ecart(&ok).contains("justifier"));
    }

    #[test]
    fn phrase_de_revision() {
        let r = RevisionCompteDto {
            compte_numero: "411000".into(),
            compte_libelle: "Clients".into(),
            nb_lignes: 4,
            solde_centimes: 2_000,
            nb_lignes_sans_piece: 0,
            nb_lignes_non_lettrees: 2,
            statut: "prepare".into(),
            commentaire: None,
            prepare_le: None,
            revu_le: None,
            ecart_cabinet_centimes: Some(0),
        };
        let p = phrase_revision(&r);
        assert!(
            p.contains("2 non lettrées")
                && p.contains("écart cabinet 0,00 €")
                && p.contains("autre personne"),
            "{p}"
        );
        assert_eq!(libelle_statut_revision("revu"), "revu");
    }

    #[test]
    fn composition_des_saisies() {
        assert!(composer_lettrer(vec![Uuid::nil()]).is_err());
        assert_eq!(
            composer_lettrer(vec![Uuid::nil(), Uuid::nil()])
                .unwrap()
                .ligne_ids
                .len(),
            2
        );
        assert!(composer_motif(" ").is_err());
        assert_eq!(composer_motif(" erreur ").unwrap(), "erreur");
        let ex = Uuid::from_u128(7).to_string();
        let b = composer_import(&ex, "2026-10-31", " Cabinet ", "411000;;1,00;").unwrap();
        assert_eq!(
            (b.source.as_str(), b.date_balance.to_string().as_str()),
            ("Cabinet", "2026-10-31")
        );
        assert!(composer_import("", "2026-10-31", "C", "x").is_err());
        assert!(composer_import(&ex, "31/10/2026", "C", "x").is_err());
        assert!(composer_import(&ex, "2026-10-31", "", "x").is_err());
        assert!(composer_import(&ex, "2026-10-31", "C", "  ").is_err());
        assert!(composer_justification("411000", "en transit").is_ok());
        assert!(composer_justification("abc", "en transit").is_err());
        assert!(composer_justification("411000", "x").is_err());
    }
}
