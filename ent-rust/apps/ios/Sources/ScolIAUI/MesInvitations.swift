#if os(iOS)
import ScolIACore
import SwiftUI

/// Mes invitations (lot AN10), miroir de `MesInvitations.kt` de l'interface Android.
struct EcranMesInvitations: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-invitations", charger: {
                Lecture(valeur: MesInvitations.ordonner(try await modele.client!.mesInvitations()), horsLigne: false, horodatage: Date())
            }) { l, recharger in
                if l.isEmpty { Text("Aucune invitation.") }
                ForEach(l) { i in Invitee(modele: modele, invitation: i, recharger: recharger) }
            }
        }
        .navigationTitle("Mes invitations")
        .masqueSiCapture()
    }
}

private struct Invitee: View {
    let modele: AppModele
    let invitation: InvitationRecue
    let recharger: () -> Void
    @State private var accompagnants: Int
    @State private var reponse: ReponseEvenement?
    @State private var envoi = false
    @State private var erreur: String?

    init(modele: AppModele, invitation: InvitationRecue, recharger: @escaping () -> Void) {
        self.modele = modele
        self.invitation = invitation
        self.recharger = recharger
        _accompagnants = State(initialValue: invitation.accompagnants)
    }

    var body: some View {
        let i = invitation
        Section(i.titre) {
            Text([MesInvitations.moment(i.debut), i.lieu ?? ""].filter { !$0.isEmpty }.joined(separator: " · "))
            if let m = i.message, !m.isEmpty { Text(m) }
            Text(MesInvitations.etat(i.etat) + (i.close ? " · réponses closes" : ""))
            if let avant = i.repondreAvant { Text("À répondre avant le \(MesInvitations.moment(avant))") }
            if !i.close {
                if i.accompagnantsMax > 0 {
                    Stepper("Accompagnants : \(accompagnants) sur \(i.accompagnantsMax)", value: $accompagnants, in: 0...i.accompagnantsMax)
                        .disabled(envoi)
                }
                Button("Je viens") { reponse = MesInvitations.reponse(i, vient: true, accompagnants: accompagnants) }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                Button("Je ne viens pas") { reponse = MesInvitations.reponse(i, vient: false, accompagnants: 0) }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                if let erreur { MessageErreur(texte: erreur) }
            }
        }
        .confirmationDialog(
            reponse.map(MesInvitations.confirmation) ?? "",
            isPresented: Binding(get: { reponse != nil }, set: { if !$0 { reponse = nil } }),
            titleVisibility: .visible,
            presenting: reponse
        ) { r in
            Button("Confirmer") { Task { await envoyer(r) } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func envoyer(_ r: ReponseEvenement) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let id = invitation.id
        do {
            _ = try await modele.cles.executer(MesInvitations.intention(id, r), famille: MesInvitations.famille(id)) { (k: String) async throws -> InvitationRecue in
                try await modele.client!.repondreInvitation(id, r, cle: k)
            }
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranMesInvitations = EcranDeclare(.mesInvitations) { EcranMesInvitations(modele: $0.modele) }
#endif
