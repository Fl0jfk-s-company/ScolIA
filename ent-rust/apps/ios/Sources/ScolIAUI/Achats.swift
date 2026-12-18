#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAchats = EcranDeclare(.achats) { EcranReceptionsAchats(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Réceptions d'achats (socle 48, CG-M1, lot CG4), miroir d'`Achats.kt` : les commandes émises ou reçues en partie, avec
/// « tout reçu conforme ». Le serveur décide de tout (droit `achats.receptionner`, alertes). Écarts, livraisons partielles,
/// commandes, factures et paiements se font sur le web. Les demandes d'achat ont leur propre module.
struct EcranReceptionsAchats: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            if let message { Text(message).font(.footnote).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "achats-commandes-\(version)", charger: {
                direct(try await ouvertSinon([CommandeAchat]()) { try await modele.client!.commandesAchats("emise") + modele.client!.commandesAchats("partielle") })
            }) { l, _ in
                let a = l.filter { Achats.receptionnable($0) }
                Section("Commandes à réceptionner") {
                    if a.isEmpty { Text("Aucune commande à réceptionner.") }
                    ForEach(a) { c in CommandeVue(modele: modele, c: c, termine: fini) }
                }
            }
            Text("Un écart ou une livraison partielle se saisit sur le web.").font(.footnote)
        }
        .navigationTitle("Réceptions")
    }

    private func fini(_ retour: String?) {
        message = retour
        version += 1
    }
}

private struct CommandeVue: View {
    let modele: AppModele
    let c: CommandeAchat
    let termine: (String?) -> Void
    @State private var dialogue = false
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Ligne(titre: c.objet, detail: "\(c.numero) · \(c.fournisseurNom)", droite: Achats.libelleEtat(c.etat))
            if let l = c.dateLivraisonPrevue { Text("Livraison prévue le \(Achats.jour(l))").font(.footnote) }
            Button("Tout reçu conforme") { dialogue = true }
                .disabled(envoi)
                .frame(minHeight: 44)
                .accessibilityIdentifier("achat-recu-\(c.id)")
        }
        .alert("Réception de \(c.numero)", isPresented: $dialogue) {
            Button("Confirmer") { Task { await recevoir() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Confirmer que tout ce qui restait à recevoir est arrivé, conforme ? Un écart ou une livraison partielle se saisit sur le web.")
        }
    }

    private func recevoir() async {
        envoi = true
        defer { envoi = false }
        var retour: String?
        do {
            let detail = try await modele.client!.detailCommandeAchat(c.id)
            var cal = Calendar(identifier: .gregorian)
            cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
            let p = cal.dateComponents([.year, .month, .day], from: Date())
            let jour = String(format: "%04d-%02d-%02d", p.year ?? 1970, p.month ?? 1, p.day ?? 1)
            if let corps = Achats.receptionComplete(detail, jour: jour) {
                let r = try await modele.cles.executer(Achats.intention("recu", c.id)) { k in try await modele.client!.recevoirCommandeAchat(c.id, corps, cle: k) }
                if !r.alertes.isEmpty { retour = r.alertes.joined(separator: " ") }
            } else {
                retour = "Rien ne reste à recevoir sur cette commande."
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            retour = error.localizedDescription
        }
        termine(retour)
    }
}
#endif
