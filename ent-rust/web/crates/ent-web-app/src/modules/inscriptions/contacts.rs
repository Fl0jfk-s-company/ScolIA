//! `/web/inscriptions/contacts` (socle 3, I10) : les familles intéressées, où elles en sont, et l'entonnoir jusqu'au
//! dossier. « Dossier déposé » se déduit de l'adresse e-mail, il ne se saisit pas.

use ent_web_api::{
    ApiError, ContactInscriptionBody, ContactInscriptionDto, ETAPES_CONTACT, ORIGINES_CONTACT,
};
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Selection,
    Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn libelle<'a>(table: &[(&str, &'a str)], code: &str) -> &'a str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre", |(_, l)| *l)
}

/// Nombre de contacts par étape, dans l'ordre de l'entonnoir.
pub fn entonnoir(liste: &[ContactInscriptionDto]) -> Vec<(&'static str, usize)> {
    ETAPES_CONTACT
        .iter()
        .map(|(code, l)| (*l, liste.iter().filter(|c| c.etape == *code).count()))
        .collect()
}

#[derive(Clone, Copy)]
struct Saisie {
    nom: RwSignal<String>,
    prenom: RwSignal<String>,
    email: RwSignal<String>,
    telephone: RwSignal<String>,
    enfant: RwSignal<String>,
    niveau: RwSignal<String>,
    annee: RwSignal<String>,
    origine: RwSignal<String>,
    etape: RwSignal<String>,
    note: RwSignal<String>,
}

impl Saisie {
    fn new() -> Self {
        let s = || RwSignal::new(String::new());
        Saisie {
            nom: s(),
            prenom: s(),
            email: s(),
            telephone: s(),
            enfant: s(),
            niveau: s(),
            annee: s(),
            origine: RwSignal::new("porte_ouverte".into()),
            etape: RwSignal::new("nouveau".into()),
            note: s(),
        }
    }

    fn remplir(self, c: Option<&ContactInscriptionDto>) {
        let v = |o: &Option<String>| o.clone().unwrap_or_default();
        let c = c.cloned();
        self.nom
            .set(c.as_ref().map(|c| c.nom.clone()).unwrap_or_default());
        self.prenom
            .set(c.as_ref().map(|c| v(&c.prenom)).unwrap_or_default());
        self.email
            .set(c.as_ref().map(|c| v(&c.email)).unwrap_or_default());
        self.telephone
            .set(c.as_ref().map(|c| v(&c.telephone)).unwrap_or_default());
        self.enfant
            .set(c.as_ref().map(|c| v(&c.enfant_prenom)).unwrap_or_default());
        self.niveau
            .set(c.as_ref().map(|c| v(&c.niveau_vise)).unwrap_or_default());
        self.annee
            .set(c.as_ref().map(|c| v(&c.annee_visee)).unwrap_or_default());
        self.origine.set(
            c.as_ref()
                .map_or("porte_ouverte".into(), |c| c.origine.clone()),
        );
        // « dossier » est déduit : on rouvre la fiche sur la dernière étape saisissable.
        self.etape.set(c.as_ref().map_or("nouveau".into(), |c| {
            if c.etape == "dossier" {
                "visite".into()
            } else {
                c.etape.clone()
            }
        }));
        self.note
            .set(c.as_ref().map(|c| v(&c.note)).unwrap_or_default());
    }

    fn corps(self) -> ContactInscriptionBody {
        let o = |s: RwSignal<String>| Some(s.get_untracked()).filter(|v| !v.trim().is_empty());
        ContactInscriptionBody {
            nom: self.nom.get_untracked(),
            prenom: o(self.prenom),
            email: o(self.email),
            telephone: o(self.telephone),
            enfant_prenom: o(self.enfant),
            niveau_vise: o(self.niveau),
            annee_visee: o(self.annee),
            origine: self.origine.get_untracked(),
            note: o(self.note),
            etape: Some(self.etape.get_untracked()),
        }
    }
}

#[component]
pub fn PageContacts() -> impl IntoView {
    let contacts = LocalResource::new(|| async { session::client().inscription_contacts().await });
    let recharger = Callback::new(move |_| contacts.refetch());
    let ouvert = RwSignal::new(false);
    let edite = RwSignal::new(None::<Uuid>);
    let filtre = RwSignal::new(String::new());
    let saisie = Saisie::new();
    let apres = Callback::new(move |_| {
        ouvert.set(false);
        contacts.refetch();
    });
    let ecriture = Ecriture::nouveau(apres);
    let ouvrir = move |c: Option<ContactInscriptionDto>| {
        edite.set(c.as_ref().map(|c| c.id));
        saisie.remplir(c.as_ref());
        ecriture.erreur.set(None);
        ouvert.set(true);
    };
    let enregistrer = move |_| {
        let (id, b) = (edite.get_untracked(), saisie.corps());
        ecriture.lancer(async move {
            session::client()
                .inscription_enregistrer_contact(id, &b)
                .await
                .map(|_| "Contact enregistré.".to_string())
        });
    };
    let supprimer = move |_| {
        let Some(id) = edite.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_supprimer_contact(id)
                .await
                .map(|_| "Contact effacé.".to_string())
        });
    };
    view! {
        <Title text="Contacts d'inscription"/>
        <EnTetePage titre="Contacts" sous_titre="Familles intéressées, avant le dossier".to_string()>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvrir(None))>"Nouveau contact"</Bouton>
            <LienBouton href="/web/inscriptions" variante=Variante::Secondaire>"Retour aux inscriptions"</LienBouton>
        </EnTetePage>
        {move || match contacts.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des contacts…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <AccesRefuse message="Les contacts sont réservés aux personnes qui gèrent les inscriptions."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contact pour le moment."/> }.into_any(),
            Some(Ok(l)) => {
                let comptes = entonnoir(&l);
                view! {
                    <ul class="liste" aria-label="Entonnoir des contacts">
                        {comptes.into_iter().map(|(lib, n)| view! { <li>{format!("{lib} : {n}")}</li> }).collect_view()}
                    </ul>
                    <Selection id="ins-contact-filtre" libelle="Afficher" valeur=filtre options={
                        std::iter::once((String::new(), "Tous".to_string()))
                            .chain(ETAPES_CONTACT.iter().map(|(c, l)| (c.to_string(), l.to_string())))
                            .collect::<Vec<_>>()
                    }/>
                    <ul class="liste">
                        {move || {
                            let f = filtre.get();
                            l.iter().filter(|c| f.is_empty() || c.etape == f).map(|c| {
                                let titre = format!("{} {}", c.prenom.clone().unwrap_or_default(), c.nom).trim().to_string();
                                let detail = [
                                    Some(libelle(&ETAPES_CONTACT, &c.etape).to_string()),
                                    c.enfant_prenom.clone().map(|e| format!("pour {e}")),
                                    c.niveau_vise.clone(),
                                    c.email.clone(),
                                    c.telephone.clone(),
                                    Some(libelle(&ORIGINES_CONTACT, &c.origine).to_string()),
                                    Some(date_heure_paris(c.cree_le)),
                                ].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                                let fiche = c.clone();
                                view! {
                                    <li class="pile">
                                        <strong>{titre}</strong>
                                        <span>{detail}</span>
                                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir(Some(fiche.clone())))>"Ouvrir la fiche"</Bouton>
                                    </li>
                                }
                            }).collect_view()
                        }}
                    </ul>
                }.into_any()
            }
        }}
        <Dialogue ouvert=ouvert titre="Fiche contact" id="ins-contact">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer(()); }>
                <ChampTexte id="ins-contact-nom" libelle="Nom du responsable" valeur=saisie.nom requis=true/>
                <ChampTexte id="ins-contact-prenom" libelle="Prénom" valeur=saisie.prenom/>
                <ChampTexte id="ins-contact-email" libelle="Adresse e-mail" valeur=saisie.email genre="email"/>
                <ChampTexte id="ins-contact-tel" libelle="Téléphone" valeur=saisie.telephone genre="tel"/>
                <ChampTexte id="ins-contact-enfant" libelle="Prénom de l'enfant" valeur=saisie.enfant/>
                <ChampTexte id="ins-contact-niveau" libelle="Niveau visé" valeur=saisie.niveau/>
                <ChampTexte id="ins-contact-annee" libelle="Année visée" valeur=saisie.annee placeholder="2027-2028"/>
                <Selection id="ins-contact-origine" libelle="Comment la famille nous a connus" valeur=saisie.origine
                    options={ORIGINES_CONTACT.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Selection id="ins-contact-etape" libelle="Où en est-on" valeur=saisie.etape
                    options={ETAPES_CONTACT.iter().filter(|(c, _)| *c != "dossier").map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <ZoneTexte id="ins-contact-note" libelle="Note" valeur=saisie.note/>
                <RetourEcriture ecriture=ecriture/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                {move || edite.get().map(|_| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(supprimer)>"Effacer ce contact"</Bouton>
                })}
            </form>
        </Dialogue>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entonnoir_compte_chaque_etape() {
        let c = |etape: &str| ContactInscriptionDto {
            id: Uuid::nil(),
            nom: "N".into(),
            prenom: None,
            email: None,
            telephone: Some("0".into()),
            enfant_prenom: None,
            niveau_vise: None,
            annee_visee: None,
            origine: "site".into(),
            note: None,
            etape: etape.into(),
            cree_le: chrono::DateTime::UNIX_EPOCH,
        };
        let r = entonnoir(&[c("nouveau"), c("dossier"), c("dossier")]);
        assert_eq!(r.first(), Some(&("À rappeler", 1)));
        assert_eq!(r.last(), Some(&("Dossier déposé", 2)));
    }
}
