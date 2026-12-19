//! Éléments communs des pièces entrantes (repris de l'ancien socle d'achats, avant sa réorganisation) : action avec motif, éditeur de lignes, messages de section.

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;

use crate::modules::comptabilite_factures::modele::composer_facture as composer_facture_ent;
use ent_types::comptabilite_achats::DeposerFactureBody;

/// Une ligne de facture en cours de saisie (toutes les zones sont du texte).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneSaisie {
    pub designation: String,
    pub quantite: String,
    pub prix_ht: String,
    pub tva: String,
    pub compte: String,
}

/// Motif obligatoire (3 caractères au moins).
pub fn composer_motif(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.chars().count() < 3 {
        return Err("Le motif est obligatoire (3 caractères au moins).".into());
    }
    Ok(s.to_string())
}

/// Facture saisie depuis une pièce entrante : une facture (jamais un avoir), sans commande, la pièce étant posée par le serveur.
pub fn composer_facture_piece(
    fournisseur: &str,
    reference: &str,
    jour_facture: &str,
    echeance: &str,
    iban_imprime: &str,
    lignes: &[LigneSaisie],
) -> Result<DeposerFactureBody, String> {
    let mut corps = Vec::new();
    for l in lignes {
        if l.designation.trim().is_empty() && l.prix_ht.trim().is_empty() {
            continue;
        }
        corps.push(
            crate::modules::comptabilite_factures::modele::composer_ligne_facture(
                &l.designation,
                &l.quantite,
                &l.prix_ht,
                &l.tva,
                &l.compte,
            )?,
        );
    }
    composer_facture_ent(
        fournisseur,
        false,
        "",
        reference,
        jour_facture,
        echeance,
        iban_imprime,
        corps,
    )
}
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::Ecriture;

/// Action qui demande un motif (refuser, bloquer, annuler…) : un repli, un champ, un bouton. Le motif est contrôlé avant l'envoi ;
/// `on_valider` reçoit le motif propre et lance l'écriture.
#[component]
pub fn ActionMotif(
    #[prop(into)] id: String,
    libelle: &'static str,
    #[prop(default = "Motif (3 caractères au moins)")] aide: &'static str,
    #[prop(optional)] variante: Variante,
    ecriture: Ecriture,
    on_valider: Callback<String>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ = format!("{id}-motif");
    view! {
        <details class="ach-action">
            <summary>{libelle}</summary>
            <ChampTexte id=champ libelle=aide valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=variante en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_motif(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(m) => {
                        erreur.set(None);
                        motif.set(String::new());
                        on_valider.run(m);
                    }
                }
            })>{libelle}</Bouton>
        </details>
    }
}

/// Champs d'une ligne en cours de saisie (un signal par zone, clé numérique croissante).
#[derive(Clone, Copy)]
pub struct ChampsLigne {
    pub cle: u32,
    pub designation: RwSignal<String>,
    pub quantite: RwSignal<String>,
    pub prix_ht: RwSignal<String>,
    pub tva: RwSignal<String>,
    pub compte: RwSignal<String>,
}

impl ChampsLigne {
    pub fn nouvelle(cle: u32) -> Self {
        Self {
            cle,
            designation: RwSignal::new(String::new()),
            quantite: RwSignal::new("1".to_string()),
            prix_ht: RwSignal::new(String::new()),
            tva: RwSignal::new(String::new()),
            compte: RwSignal::new(String::new()),
        }
    }

    pub fn saisie(&self) -> LigneSaisie {
        LigneSaisie {
            designation: self.designation.get(),
            quantite: self.quantite.get(),
            prix_ht: self.prix_ht.get(),
            tva: self.tva.get(),
            compte: self.compte.get(),
        }
    }
}

/// Liste de lignes éditable. `lignes` porte les champs ; `prochaine` donne la clé suivante.
#[derive(Clone, Copy)]
pub struct Lignes {
    pub champs: RwSignal<Vec<ChampsLigne>>,
    prochaine: RwSignal<u32>,
}

impl Lignes {
    pub fn nouveau() -> Self {
        Self {
            champs: RwSignal::new(vec![ChampsLigne::nouvelle(0)]),
            prochaine: RwSignal::new(1),
        }
    }

    pub fn ajouter(&self) {
        let cle = self.prochaine.get_untracked();
        self.prochaine.set(cle + 1);
        self.champs.update(|v| v.push(ChampsLigne::nouvelle(cle)));
    }

    pub fn retirer(&self, cle: u32) {
        self.champs.update(|v| {
            if v.len() > 1 {
                v.retain(|l| l.cle != cle);
            }
        });
    }

    pub fn saisies(&self) -> Vec<LigneSaisie> {
        self.champs.get().iter().map(ChampsLigne::saisie).collect()
    }

    pub fn saisies_sans_suivi(&self) -> Vec<LigneSaisie> {
        self.champs
            .get_untracked()
            .iter()
            .map(|l| LigneSaisie {
                designation: l.designation.get_untracked(),
                quantite: l.quantite.get_untracked(),
                prix_ht: l.prix_ht.get_untracked(),
                tva: l.tva.get_untracked(),
                compte: l.compte.get_untracked(),
            })
            .collect()
    }
}

#[component]
pub fn EditeurLignes(#[prop(into)] prefixe: String, lignes: Lignes) -> impl IntoView {
    let prefixe = StoredValue::new(prefixe);
    view! {
        <fieldset class="ach-lignes">
            <legend>"Lignes"</legend>
            <For
                each=move || lignes.champs.get()
                key=|l| l.cle
                children=move |l| {
                    let p = prefixe.get_value();
                    let cle = l.cle;
                    view! {
                        <div class="ach-ligne">
                            <ChampTexte id=format!("{p}-des-{cle}") libelle="Désignation" valeur=l.designation/>
                            <ChampTexte id=format!("{p}-qte-{cle}") libelle="Quantité" valeur=l.quantite inputmode="numeric"/>
                            <ChampTexte id=format!("{p}-pu-{cle}") libelle="Prix unitaire HT (€)" valeur=l.prix_ht inputmode="decimal"/>
                            <ChampTexte id=format!("{p}-tva-{cle}") libelle="TVA (%), vide : taux par défaut" valeur=l.tva inputmode="decimal"/>
                            <ChampTexte id=format!("{p}-cpt-{cle}") libelle="Compte (facultatif)" valeur=l.compte/>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| lignes.retirer(cle))>"Retirer la ligne"</Bouton>
                        </div>
                    }
                }
            />
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lignes.ajouter())>"Ajouter une ligne"</Bouton>
        </fieldset>
    }
}

/// Message d'une section dont le chargement a échoué, sans rien casser autour : on le dit.
pub fn message_section(titre: &str, e: &ApiError) -> String {
    match e {
        ApiError::Interdit(_) => format!("{titre} : non accessible avec vos droits."),
        autre => format!("{titre} : {}", autre.message_utilisateur()),
    }
}

/// Le moteur de droits donne au moins une de ces actions (le serveur reste juge : l'écran ne propose que ce qui peut réussir).
pub fn a_un(moteur: &DroitsMoteur, actions: &[&str]) -> bool {
    actions.iter().any(|a| moteur.a(a))
}
