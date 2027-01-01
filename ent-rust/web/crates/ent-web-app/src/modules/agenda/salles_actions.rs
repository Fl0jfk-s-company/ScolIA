//! Actions sur une réservation : détail (clic dans la grille) et confirmation d'annulation, avec motif.

use ent_types::agenda::{DemandeEchangeSalle, ReservationVue};
use ent_web_ui::{Bouton, ChampTexte, Dialogue, Variante};
use leptos::prelude::*;

use super::modele::{composer_annulation, libelle_statut_reservation};
use super::salles_formulaire::Formulaire;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[derive(Clone, Copy)]
pub struct Actions {
    /// Réservation dont le détail est ouvert.
    choisie: RwSignal<Option<ReservationVue>>,
    detail: RwSignal<bool>,
    /// Annulation à confirmer : la réservation et « toute la série à venir ».
    a_annuler: RwSignal<Option<(ReservationVue, bool)>>,
    confirmation: RwSignal<bool>,
    motif: RwSignal<String>,
    erreur: RwSignal<Option<String>>,
    /// Échange de salle avec un cours, à confirmer.
    echange: RwSignal<Option<DemandeEchangeSalle>>,
    echange_ouvert: RwSignal<bool>,
}

impl Actions {
    pub fn nouveau() -> Self {
        Self {
            choisie: RwSignal::new(None),
            detail: RwSignal::new(false),
            a_annuler: RwSignal::new(None),
            confirmation: RwSignal::new(false),
            motif: RwSignal::new(String::new()),
            erreur: RwSignal::new(None),
            echange: RwSignal::new(None),
            echange_ouvert: RwSignal::new(false),
        }
    }

    pub fn ouvrir(&self, r: ReservationVue) {
        self.choisie.set(Some(r));
        self.detail.set(true);
    }

    /// La salle est prise par un cours : demander à l'échanger.
    pub fn demander_echange(&self, d: DemandeEchangeSalle) {
        self.motif.set(String::new());
        self.echange.set(Some(d));
        self.echange_ouvert.set(true);
    }

    /// Rien n'est envoyé avant la confirmation.
    pub fn demander_annulation(&self, r: ReservationVue, serie: bool) {
        self.detail.set(false);
        self.motif.set(String::new());
        self.erreur.set(None);
        self.a_annuler.set(Some((r, serie)));
        self.confirmation.set(true);
    }

    fn confirmer(self, ecriture: Ecriture) {
        let Some((r, serie)) = self.a_annuler.get_untracked() else {
            return;
        };
        match composer_annulation(r.concerne, &self.motif.get_untracked(), serie) {
            Err(m) => self.erreur.set(Some(m)),
            Ok(a) => {
                self.confirmation.set(false);
                ecriture.lancer(async move {
                    let n = session::client()
                        .agenda_annuler_reservation(r.id, &a)
                        .await?;
                    Ok(if n > 1 {
                        format!("{n} dates annulées.")
                    } else {
                        "Réservation annulée.".to_string()
                    })
                });
            }
        }
    }
}

fn description(r: &ReservationVue) -> String {
    format!(
        "{} · {} de {} à {} · {}",
        r.salle_libelle,
        r.jour.format("%d/%m/%Y"),
        r.heure_debut.format("%H:%M"),
        r.heure_fin.format("%H:%M"),
        r.intitule
    )
}

#[component]
pub fn DialoguesReservation(
    actions: Actions,
    formulaire: Formulaire,
    ecriture: Ecriture,
) -> impl IntoView {
    let f = formulaire;
    view! {
        <Dialogue ouvert=actions.detail titre="Réservation" id="sal-detail">
            {move || actions.choisie.get().map(|r| {
                let en_serie = r.serie_id.is_some();
                let qui = [
                    r.demandeur_nom.clone().map(|n| format!("Réservée par {n}")),
                    r.pour_nom.clone().map(|n| format!("pour {n}")),
                ].into_iter().flatten().collect::<Vec<_>>().join(" ");
                let complements = [
                    r.matiere.clone(),
                    r.classe.clone(),
                    r.commentaire.clone(),
                    r.mise_en_place.clone().map(|m| format!("Mise en place : {m}")),
                ].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let (r1, r2, r3, r4) = (r.clone(), r.clone(), r.clone(), r.clone());
                let modifier = move |r: &ReservationVue, serie: bool| {
                    actions.detail.set(false);
                    f.reprendre(r, true, serie);
                };
                view! {
                    <p>{description(&r)}</p>
                    <p>{qui}</p>
                    <p>{complements}</p>
                    <p>{libelle_statut_reservation(&r.statut)}</p>
                    <div class="sal-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modifier(&r1, false))>
                            "Modifier"
                        </Bouton>
                        {en_serie.then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modifier(&r2, true))>
                                "Modifier la série"
                            </Bouton>
                        })}
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| actions.demander_annulation(r3.clone(), false))>
                            "Annuler la réservation"
                        </Bouton>
                        {en_serie.then(|| view! {
                            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| actions.demander_annulation(r4.clone(), true))>
                                "Annuler la série"
                            </Bouton>
                        })}
                    </div>
                }
            })}
        </Dialogue>
        <Dialogue ouvert=actions.echange_ouvert titre="Demander l'échange de salle" id="sal-echange">
            <p>"La salle est occupée par un cours. Les personnes qui gèrent l'emploi du temps reçoivent votre demande ; rien ne change tant qu'elles n'ont pas agi."</p>
            <ChampTexte id="sal-echange-motif" libelle="Motif (facultatif)" valeur=actions.motif/>
            <div class="sal-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(mut d) = actions.echange.get_untracked() else { return };
                    d.motif = Some(actions.motif.get_untracked());
                    actions.echange_ouvert.set(false);
                    ecriture.lancer(async move {
                        session::client().agenda_demander_echange_salle(&d).await?;
                        Ok("Demande envoyée.".to_string())
                    });
                })>
                    "Envoyer la demande"
                </Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=actions.confirmation titre="Confirmer l'annulation" id="sal-annulation">
            {move || actions.a_annuler.get().map(|(r, serie)| {
                let libelle_motif = if r.concerne {
                    "Motif (facultatif)"
                } else {
                    "Motif (obligatoire : réservation d'un collègue)"
                };
                view! {
                    <p>{description(&r)}</p>
                    {serie.then(|| view! {
                        <p><strong>"Toutes les dates de la série, à partir de celle-ci, seront annulées."</strong></p>
                    })}
                    <ChampTexte id="sal-annulation-motif" libelle=libelle_motif valeur=actions.motif/>
                    {move || actions.erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <div class="sal-actions">
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| actions.confirmer(ecriture))>
                            {if serie { "Annuler la série" } else { "Annuler la réservation" }}
                        </Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| actions.confirmation.set(false))>
                            "Garder"
                        </Bouton>
                    </div>
                }
            })}
        </Dialogue>
    }
}
