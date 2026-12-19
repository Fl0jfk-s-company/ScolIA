//! Remboursements et crédits (socle 25, lot P7) : espace famille `/web/mes-remboursements` (le payeur choisit virement,
//! chèque ou imputation ; un IBAN saisi se signe par passkey) et comptabilité `/web/remboursements` (crédits, lots de
//! virements à double validation). Le serveur décide ; l'écran n'affiche jamais un IBAN complet.

mod modele;

use ent_types::paiements_remboursements::{LotRemboursementDto, RemboursementDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::recouvrement::euros;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::webauthn;

use modele::{iban_plausible, libelle_etat, libelle_etat_lot, libelle_motif, peut_choisir, ton_etat};

pub const ADRESSE_MES_REMBOURSEMENTS: &str = "/web/mes-remboursements";
pub const ADRESSE_REMBOURSEMENTS: &str = "/web/remboursements";

fn echec_navigateur(m: String) -> ApiError {
    ApiError::Invalide(m)
}

#[component]
pub fn PageRemboursementsFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().remboursements().await }
    });
    view! {
        <Title text="Mes remboursements"/>
        <EnTetePage titre="Mes remboursements"
            sous_titre="Un crédit sur votre compte ? Choisissez comment le retrouver".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun crédit" message="Aucun remboursement n'est en cours pour vous."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <CarteRemboursement r=r ecriture=ecriture famille=true/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn CarteRemboursement(r: RemboursementDto, ecriture: Ecriture, famille: bool) -> impl IntoView {
    let id = r.id;
    let choix = RwSignal::new("virement_mandat".to_string());
    let iban = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let valider = move || {
        let c = choix.get_untracked();
        let corps = match c.as_str() {
            "virement_mandat" => serde_json::json!({ "mode": "virement", "iban_origine": "mandat" }),
            "virement_saisi" => {
                let (i, t) = (iban.get_untracked(), titulaire.get_untracked());
                if !iban_plausible(&i) || t.trim().is_empty() {
                    invalide.set(Some("Indiquez un IBAN valide et le titulaire du compte.".into()));
                    return;
                }
                serde_json::json!({ "mode": "virement", "iban_origine": "saisi", "iban": i, "titulaire": t.trim() })
            }
            "cheque" => serde_json::json!({ "mode": "cheque" }),
            _ => serde_json::json!({ "mode": "imputation" }),
        };
        invalide.set(None);
        let saisi = c == "virement_saisi";
        ecriture.lancer(async move {
            let client = session::client();
            let r = client.remboursement_choisir(id, corps).await?;
            if saisi && r.signature_attendue {
                let defi = client.remboursement_defi(id).await?;
                let assertion = webauthn::signer_defi(&defi.options).await.map_err(echec_navigateur)?;
                client.remboursement_signer(id, defi.defi_id, assertion).await?;
            }
            Ok("Votre choix est enregistré.".to_string())
        });
    };
    let signer = move || {
        ecriture.lancer(async move {
            let client = session::client();
            let defi = client.remboursement_defi(id).await?;
            let assertion = webauthn::signer_defi(&defi.options).await.map_err(echec_navigateur)?;
            client.remboursement_signer(id, defi.defi_id, assertion).await?;
            Ok("Compte confirmé.".to_string())
        });
    };
    let refuser = move || {
        ecriture.lancer(async move {
            session::client().remboursement_refuser(id).await?;
            Ok("Remboursement refusé.".to_string())
        });
    };
    let options = vec![
        ("virement_mandat".to_string(), "Virement sur le compte de mon mandat".to_string()),
        ("virement_saisi".to_string(), "Virement sur un autre compte (IBAN à saisir)".to_string()),
        ("cheque".to_string(), "Chèque".to_string()),
        ("imputation".to_string(), "Déduire de ma prochaine facture".to_string()),
    ];
    let a_choisir = peut_choisir(&r.etat) && famille;
    view! {
        <section class="pile carte" aria-label=format!("Crédit de {}", euros(r.montant_centimes))>
            <h2 class="vs-section-titre">{format!("{} — {}", libelle_motif(&r.motif_credit), euros(r.montant_centimes))}</h2>
            <p><Badge libelle=libelle_etat(&r.etat).to_string() ton=ton_etat(&r.etat)/>
                {r.dormant.then_some(" — sans réponse, à relancer")}</p>
            {r.iban_masque.clone().map(|m| view! { <p>"Compte : "<strong>{m}</strong>{r.titulaire.clone().map(|t| format!(" ({t})"))}</p> })}
            {r.facture_cible_numero.clone().map(|n| view! { <p>"Imputé sur la facture "{n}</p> })}
            {r.lot_numero.clone().map(|n| view! { <p class="texte-attenue">"Lot de virements "{n}</p> })}
            {(r.signature_attendue && famille).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Confirmez ce compte avec votre passkey pour lancer le virement.".to_string()/>
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| signer())>"Confirmer avec ma passkey"</Bouton>
            })}
            {a_choisir.then(|| view! {
                <Selection id=format!("remb-choix-{id}") libelle="Comment retrouver ce crédit ?" valeur=choix options=options/>
                {move || (choix.get() == "virement_saisi").then(|| view! {
                    <ChampTexte id=format!("remb-iban-{id}") libelle="IBAN".to_string() valeur=iban requis=true/>
                    <ChampTexte id=format!("remb-titulaire-{id}") libelle="Titulaire du compte".to_string() valeur=titulaire requis=true/>
                    <p class="texte-attenue">"L'IBAN est chiffré, ne s'affiche plus en entier, et doit être celui de votre foyer."</p>
                })}
                {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="rangee">
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| valider())>"Valider mon choix"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| refuser())>"Je ne veux pas de remboursement"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
pub fn PageRemboursementsPersonnel() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().remboursements().await }
    });
    let lots = LocalResource::new(move || {
        version.get();
        async { session::client().lots_remboursement().await }
    });
    let balayer = move || {
        ecriture.lancer(async move {
            let b = session::client().remboursements_balayage().await?;
            Ok(format!("{} crédit(s) proposé(s), {} dormant(s).", b.propositions, b.dormants))
        });
    };
    view! {
        <Title text="Remboursements et crédits"/>
        <EnTetePage titre="Remboursements et crédits"
            sous_titre="Crédits des familles, lots de virements à double validation".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        <div class="rangee">
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| balayer())>"Détecter les crédits à rembourser"</Bouton>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun crédit" message="Aucun remboursement en cours."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <CarteRemboursement r=r ecriture=ecriture famille=false/> }).collect_view().into_any(),
        }}
        <h2 class="vs-section-titre">"Lots de virements"</h2>
        {move || match lots.get() {
            Some(Ok(l)) => l.into_iter().map(|lot| view! { <CarteLot lot=lot ecriture=ecriture/> }).collect_view().into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn CarteLot(lot: LotRemboursementDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = lot.id;
    let mdp = RwSignal::new(String::new());
    let geste = move |nom: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client().lot_remboursement_geste(id, nom, None).await?;
            Ok(message.to_string())
        });
    };
    let valider = move || {
        let m = mdp.get_untracked();
        ecriture.lancer(async move {
            session::client().lot_remboursement_valider(id, &m).await?;
            Ok("Validation enregistrée.".to_string())
        });
    };
    let etat = lot.etat.clone();
    view! {
        <section class="pile carte" aria-label=format!("Lot {}", lot.numero)>
            <h2 class="vs-section-titre">{format!("Lot {}", lot.numero)}</h2>
            <p><Badge libelle=libelle_etat_lot(&lot.etat).to_string()/>
                {format!(" — {} virement(s), {}, exécution le {}", lot.nb_paiements, euros(lot.total_centimes), lot.date_execution.format("%d/%m/%Y"))}</p>
            <div class="rangee">
                {(etat == "brouillon").then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("soumission", "Lot soumis à validation."))>"Soumettre à validation"</Bouton>
                })}
                {(etat == "genere").then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("remise", "Lot remis à la banque."))>"Marquer comme remis à la banque"</Bouton>
                })}
                {(etat != "remis" && etat != "annule").then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("annulation", "Lot annulé."))>"Annuler le lot"</Bouton>
                })}
            </div>
            {(etat == "a_valider").then(|| view! {
                <ChampTexte id=format!("lot-mdp-{id}") libelle="Votre mot de passe (validation)".to_string() valeur=mdp genre="password" requis=true autocomplete="current-password"/>
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| valider())>"Valider le lot"</Bouton>
            })}
        </section>
    }
}
