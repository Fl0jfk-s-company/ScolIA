#if os(iOS)
import ScolIACore
import SwiftUI

/// Acceptation d'une invitation d'agent (MB3c). Ouvrir le lien n'agit jamais : l'aperçu n'a aucun effet, l'acceptation
/// part d'un bouton. Les mots de passe restent en mémoire et sont effacés à l'envoi.
struct EcranInvitation: View {
    @Bindable var modele: AppModele
    let inv: InvitationEnCours
    @State private var mdp = ""
    @State private var confirmation = ""
    @State private var email = ""
    @State private var nom = ""
    @State private var refus: String?

    var body: some View {
        NavigationStack {
            Form {
                if let fin = inv.acceptee {
                    Section {
                        Text("Invitation acceptée.")
                        if fin.passkeyAEnroler {
                            Text("À votre première connexion, vous enregistrerez une passkey : elle est nécessaire pour accéder à votre espace.")
                        }
                        if fin.avantArrivee { Text("Votre accès sera complet à votre date d'arrivée.") }
                        Button(estConnecte ? "Continuer" : "Me connecter") { modele.fermerInvitation() }
                    }
                } else if let a = inv.apercu {
                    Section {
                        Text("Vous êtes invité(e) à rejoindre votre établissement avec le profil « \(a.profil) ».")
                        if a.avantArrivee {
                            Text("Votre engagement commence plus tard : l'accès sera réduit jusqu'à votre date d'arrivée.")
                        }
                    }
                    switch ParcoursInvitation.parcours(a) {
                    case .rattacher:
                        Section {
                            Text("Vous êtes connecté avec votre compte. Confirmez le rattachement de ce compte à cet établissement.")
                            Button("Confirmer le rattachement") { modele.accepterInvitation(ParcoursInvitation.rattachement()) }
                                .disabled(modele.occupe)
                        }
                    case .creer(let parQr):
                        Section {
                            if parQr {
                                TextField("Votre nom", text: $nom).textContentType(.name)
                                TextField("Adresse e-mail", text: $email)
                                    .textContentType(.emailAddress).keyboardType(.emailAddress)
                                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                            }
                            SecureField("Mot de passe (12 caractères au moins)", text: $mdp).textContentType(.newPassword)
                            SecureField("Confirmer le mot de passe", text: $confirmation).textContentType(.newPassword)
                            Button("Accepter l'invitation") {
                                switch ParcoursInvitation.saisieCreation(parQr: parQr, motDePasse: mdp, confirmation: confirmation, email: email, nom: nom) {
                                case .refus(let m): refus = m
                                case .ok(let corps):
                                    refus = nil
                                    modele.accepterInvitation(corps)
                                    mdp = ""
                                    confirmation = ""
                                }
                            }
                            .disabled(modele.occupe)
                        }
                    }
                    Section { Button("Plus tard") { modele.fermerInvitation() } }
                } else if modele.occupe {
                    Section { Text("Vérification de l'invitation…") }
                } else {
                    Section {
                        Text("Cette invitation est invalide, expirée ou déjà utilisée. Demandez à votre établissement de vous en envoyer une nouvelle.")
                        Button("Fermer") { modele.fermerInvitation() }
                    }
                }
                if let e = refus ?? modele.erreur { Section { MessageErreur(texte: e) } }
            }
            .navigationTitle("Rejoindre")
        }
    }

    private var estConnecte: Bool {
        if case .connecte = modele.etat { return true }
        return false
    }
}
#endif
