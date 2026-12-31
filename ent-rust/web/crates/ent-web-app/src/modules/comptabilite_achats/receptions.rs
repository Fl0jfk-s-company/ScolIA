//! Colis reçus à l'accueil, factures attendues, livré non facturé et marché de denrées (socle 48, compléments CG4). L'écran
//! n'ajoute aucune règle : droits, prix de la mercuriale et délais sont ceux du serveur.

use ent_types::comptabilite_achats::{
    ColisDto, CommandeDto, CommanderDenreesBody, CreerDenreeBody, DenreeDto,
    LigneCommandeDenreeBody, PrixDenreeBody, RecevoirColisBody, ReglerReceptionsBody,
    SuiviReceptionsDto, TraiterColisBody,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn jour(s: &str) -> Result<chrono::NaiveDate, String> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| "Date obligatoire.".to_string())
}

pub fn phrase_colis(c: &ColisDto) -> String {
    let transporteur = c
        .transporteur
        .as_deref()
        .map(|t| format!(" ({t})"))
        .unwrap_or_default();
    let etat = match &c.commande_numero {
        Some(n) => format!("commande {n}, à contrôler"),
        None => "à identifier".to_string(),
    };
    format!(
        "{} : {}{transporteur}, {etat}",
        c.recu_le.format("%d/%m/%Y"),
        c.description
    )
}

/// Quantités saisies `produit;quantité`, une ligne par produit, désigné par son libellé.
pub fn composer_commande_denrees(
    denrees: &[DenreeDto],
    fournisseur: Uuid,
    date_livraison: &str,
    texte: &str,
) -> Result<CommanderDenreesBody, String> {
    let date_livraison = jour(date_livraison)?;
    let mut lignes = Vec::new();
    for l in texte.lines().filter(|l| !l.trim().is_empty()) {
        let (nom, quantite) = l
            .split_once(';')
            .ok_or_else(|| format!("« {l} » : format « produit;quantité » attendu."))?;
        let nom = nom.trim();
        let produit = denrees
            .iter()
            .find(|d| d.fournisseur_id == fournisseur && d.libelle.eq_ignore_ascii_case(nom))
            .ok_or_else(|| format!("Produit inconnu chez ce fournisseur : {nom}."))?;
        lignes.push(LigneCommandeDenreeBody {
            produit_id: produit.id,
            quantite: quantite
                .trim()
                .parse()
                .map_err(|_| format!("{nom} : quantité entière attendue."))?,
        });
    }
    if lignes.is_empty() {
        return Err("Indiquez au moins un produit.".into());
    }
    Ok(CommanderDenreesBody {
        fournisseur_id: fournisseur,
        date_livraison,
        lignes,
    })
}

#[component]
pub fn SuiviReceptions() -> impl IntoView {
    let suivi = LocalResource::new(|| async { session::client().cg_suivi_receptions().await });
    let commandes = LocalResource::new(|| async { session::client().cg_commandes(None).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        suivi.refetch();
        commandes.refetch();
    }));
    view! {
        <section aria-labelledby="ac-colis">
            <h2 id="ac-colis" class="vs-section-titre">"Colis, factures attendues et livré à facturer"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match (suivi.get(), commandes.get()) {
                (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement du suivi des réceptions…"/> }.into_any(),
                // Comptabilité non ouverte ou droit absent : rien à montrer.
                (Some(Err(ent_web_api::ApiError::Interdit(_) | ent_web_api::ApiError::Introuvable(_))), _) => ().into_any(),
                (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
                (Some(Ok(s)), Some(c)) => view! { <Suivi s=s commandes=c.unwrap_or_default() ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Suivi(s: SuiviReceptionsDto, commandes: Vec<CommandeDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let recoit = moteur.get_untracked().a("achats.receptionner");
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Commande inconnue".to_string()))
            .chain(
                commandes
                    .iter()
                    .filter(|c| matches!(c.etat.as_str(), "emise" | "partielle"))
                    .map(|c| {
                        (
                            c.id.to_string(),
                            format!("{} · {} · {}", c.numero, c.fournisseur_nom, c.objet),
                        )
                    }),
            )
            .collect();
    let description = RwSignal::new(String::new());
    let transporteur = RwSignal::new(String::new());
    let commande = RwSignal::new(String::new());
    let jours = RwSignal::new(s.facture_attendue_jours.to_string());
    let erreur = RwSignal::new(None::<String>);
    let opts = options.clone();
    view! {
        <h3>"Colis en attente"</h3>
        {if s.colis.is_empty() {
            view! { <p class="texte-attenue">"Aucun colis en attente."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {s.colis.iter().map(|c| {
                        let id = c.id;
                        let choix = RwSignal::new(String::new());
                        let a_identifier = c.commande_id.is_none();
                        let texte = phrase_colis(c);
                        let opts = opts.clone();
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                {(recoit && a_identifier).then(|| view! {
                                    <Selection id=format!("ac-colis-{id}") libelle="Commande" valeur=choix options=opts/>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let b = TraiterColisBody { commande_id: Uuid::parse_str(&choix.get_untracked()).ok() };
                                        ecriture.lancer(async move {
                                            session::client().cg_traiter_colis(id, &b).await?;
                                            Ok("Colis traité.".to_string())
                                        })
                                    })>"Rattacher (sans commande : retourner)"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {recoit.then(|| view! {
            <details>
                <summary>"Enregistrer un colis reçu"</summary>
                <ChampTexte id="ac-colis-desc" libelle="Ce qui est arrivé" valeur=description/>
                <ChampTexte id="ac-colis-transp" libelle="Transporteur (facultatif)" valeur=transporteur/>
                <Selection id="ac-colis-cmd" libelle="Commande" valeur=commande options=options/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let d = description.get_untracked().trim().to_string();
                    if d.is_empty() {
                        erreur.set(Some("Décrivez le colis.".into()));
                        return;
                    }
                    erreur.set(None);
                    let b = RecevoirColisBody {
                        description: d,
                        transporteur: Some(transporteur.get_untracked()).filter(|t| !t.trim().is_empty()),
                        commande_id: Uuid::parse_str(&commande.get_untracked()).ok(),
                    };
                    ecriture.lancer(async move {
                        session::client().cg_recevoir_colis(&b).await?;
                        Ok("Colis enregistré. La réception de la commande le marquera contrôlé.".to_string())
                    })
                })>"Enregistrer le colis"</Bouton>
            </details>
        })}
        <h3>"Factures attendues et non reçues"</h3>
        {if s.factures_attendues.is_empty() {
            view! { <p class="texte-attenue">"Aucune."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {s.factures_attendues.iter().map(|f| view! { <li class="voy-ligne">{format!("{} {} ({}) : échéance du {}, {} HT", f.contrat_numero, f.objet, f.fournisseur, f.date_echeance.format("%d/%m/%Y"), euros(f.montant_ht_centimes))}</li> }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3>"Livré et pas encore facturé"</h3>
        {if s.a_facturer.is_empty() {
            view! { <p class="texte-attenue">"Tout est facturé."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {s.a_facturer.iter().map(|a| view! { <li class="voy-ligne">{format!("{} : {} sur {} commande(s)", a.fournisseur, euros(a.montant_ttc_centimes), a.nb_commandes)}</li> }).collect_view()}
                </ul>
                <p class="texte-attenue">"Une facture récapitulative doit correspondre à ces montants."</p>
            }.into_any()
        }}
        {moteur.get_untracked().a("comptabilite.parametrer").then(|| view! {
            <ChampTexte id="ac-delai" libelle="Signaler une facture attendue après (jours)" valeur=jours/>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match jours.get_untracked().trim().parse() {
                    Err(_) => erreur.set(Some("Nombre de jours entier.".into())),
                    Ok(n) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_regler_receptions(&ReglerReceptionsBody { facture_attendue_jours: n }).await?;
                            Ok("Délai enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer le délai"</Bouton>
        })}
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
    }
}

#[component]
pub fn Denrees() -> impl IntoView {
    let moteur = use_droits_moteur();
    let denrees = LocalResource::new(|| async { session::client().cg_denrees().await });
    let fournisseurs =
        LocalResource::new(|| async { session::client().cg_fournisseurs_choix().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| denrees.refetch()));
    let fournisseur = RwSignal::new(String::new());
    let produit = RwSignal::new(String::new());
    let unite = RwSignal::new("kg".to_string());
    let compte = RwSignal::new("606100".to_string());
    let produit_prix = RwSignal::new(String::new());
    let prix = RwSignal::new(String::new());
    let tva = RwSignal::new("5.5".to_string());
    let du = RwSignal::new(String::new());
    let livraison = RwSignal::new(String::new());
    let quantites = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || moteur.get().a("achats.commander").then(|| view! {
            <details>
                <summary>"Marché de denrées (mercuriale et commande du jour)"</summary>
                <RetourEcriture ecriture=ecriture/>
                {move || {
                    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un fournisseur".to_string()))
                        .chain(fournisseurs.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|f| (f.id.to_string(), f.raison_sociale)))
                        .collect();
                    view! { <Selection id="ac-den-four" libelle="Fournisseur" valeur=fournisseur options=choix/> }
                }}
                {move || match denrees.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement de la mercuriale…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| denrees.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let choisies: Vec<DenreeDto> = l.into_iter().filter(|d| d.fournisseur_id.to_string() == fournisseur.get()).collect();
                        let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un produit".to_string()))
                            .chain(choisies.iter().map(|d| (d.id.to_string(), d.libelle.clone())))
                            .collect();
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {choisies.iter().map(|d| {
                                    let prix = d.pu_ht_centimes.map_or_else(|| "sans prix en vigueur".to_string(), |p| format!("{} HT", euros(p)));
                                    view! { <li class="voy-ligne">{format!("{} ({}) : {prix}", d.libelle, d.unite)}</li> }
                                }).collect_view()}
                            </ul>
                            <Selection id="ac-den-prod-prix" libelle="Nouveau prix pour" valeur=produit_prix options=options/>
                        }.into_any()
                    }
                }}
                <ChampTexte id="ac-den-prix" libelle="Prix HT (euros)" valeur=prix/>
                <ChampTexte id="ac-den-tva" libelle="TVA (%)" valeur=tva/>
                <ChampTexte id="ac-den-du" libelle="Applicable à partir du" valeur=du genre="date"/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let taux: Result<f64, _> = tva.get_untracked().trim().replace(',', ".").parse();
                    match (Uuid::parse_str(&produit_prix.get_untracked()), centimes_depuis_saisie(&prix.get_untracked()), taux, jour(&du.get_untracked())) {
                        (Err(_), ..) => erreur.set(Some("Choisissez un produit.".into())),
                        (_, Err(m), ..) => erreur.set(Some(m)),
                        (_, _, Err(_), _) => erreur.set(Some("TVA illisible.".into())),
                        (_, _, _, Err(m)) => erreur.set(Some(m)),
                        (Ok(id), Ok(p), Ok(t), Ok(d)) => {
                            erreur.set(None);
                            let b = PrixDenreeBody { du: d, pu_ht_centimes: p, tva_bp: (t * 100.0).round() as i32 };
                            ecriture.lancer(async move {
                                session::client().cg_prix_denree(id, &b).await?;
                                Ok("Prix ajouté à la mercuriale.".to_string())
                            })
                        }
                    }
                })>"Ajouter le prix"</Bouton>
                <ChampTexte id="ac-den-nom" libelle="Nouveau produit" valeur=produit/>
                <ChampTexte id="ac-den-unite" libelle="Unité" valeur=unite/>
                <ChampTexte id="ac-den-compte" libelle="Compte de charge" valeur=compte/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match Uuid::parse_str(&fournisseur.get_untracked()) {
                        Err(_) => erreur.set(Some("Choisissez un fournisseur.".into())),
                        Ok(f) => {
                            erreur.set(None);
                            let b = CreerDenreeBody { fournisseur_id: f, libelle: produit.get_untracked(), unite: unite.get_untracked(), compte_numero: compte.get_untracked() };
                            ecriture.lancer(async move {
                                session::client().cg_creer_denree(&b).await?;
                                Ok("Produit ajouté.".to_string())
                            })
                        }
                    }
                })>"Ajouter le produit"</Bouton>
                <h4>"Commande du jour"</h4>
                <ChampTexte id="ac-den-liv" libelle="Livraison le" valeur=livraison genre="date"/>
                <ZoneTexte id="ac-den-qte" libelle="Une ligne par produit : produit;quantité" valeur=quantites/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let l = denrees.get_untracked().and_then(Result::ok).unwrap_or_default();
                    let b = Uuid::parse_str(&fournisseur.get_untracked())
                        .map_err(|_| "Choisissez un fournisseur.".to_string())
                        .and_then(|f| composer_commande_denrees(&l, f, &livraison.get_untracked(), &quantites.get_untracked()));
                    match b {
                        Err(m) => erreur.set(Some(m)),
                        Ok(b) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                let c = session::client().cg_commander_denrees(&b).await?;
                                Ok(format!("Commande {} passée.", c.commande.numero))
                            })
                        }
                    }
                })>"Commander"</Bouton>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            </details>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_commande_de_denrees_se_compose() {
        let fournisseur = Uuid::from_u128(1);
        let denrees = [DenreeDto {
            id: Uuid::from_u128(2),
            fournisseur_id: fournisseur,
            fournisseur: "Primeurs".into(),
            libelle: "Pommes".into(),
            unite: "kg".into(),
            compte_numero: "606100".into(),
            pu_ht_centimes: Some(200),
            tva_bp: Some(550),
        }];
        let b =
            composer_commande_denrees(&denrees, fournisseur, "2026-10-15", "pommes; 20").unwrap();
        assert_eq!(b.lignes[0].quantite, 20);
        assert!(
            composer_commande_denrees(&denrees, fournisseur, "2026-10-15", "Poires;1").is_err()
        );
        assert!(composer_commande_denrees(&denrees, fournisseur, "", "Pommes;1").is_err());
    }
}
