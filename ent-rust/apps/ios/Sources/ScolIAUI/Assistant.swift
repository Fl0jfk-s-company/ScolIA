#if os(iOS)
import ScolIACore
import SwiftUI

/// Assistant (socle 30), miroir de `Assistant.kt` : questions sur les documents de l'établissement. L'assistant ne répond qu'à
/// partir des documents publiés pour la personne, les sources sont toujours montrées. Rien n'est gardé (ni cache hors ligne,
/// ni historique) ; la mention « assistant automatique » est toujours visible. Le serveur juge.
struct EcranAssistant: View {
    let modele: AppModele
    @State private var question = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var reponse: ReponseDocument?

    var body: some View {
        Form {
            Section {
                Text(Assistant.mentionParDefaut).font(.footnote).foregroundStyle(.secondary)
            }
            Section {
                TextField("Votre question sur les documents de l'établissement", text: $question, axis: .vertical).lineLimit(2...6)
                BoutonDictee { question = Dictee.ajouter(question, $0) }
                Text("Seule votre question est transmise, avec les extraits des documents publiés pour vous.")
                    .font(.footnote).foregroundStyle(.secondary)
                if tente, let e = Assistant.erreur(question) { Text(e).foregroundStyle(.red) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Demander à l'assistant") { Task { await lancer(avecAssistant: true) } }.disabled(envoi)
                Button("Chercher seulement") { Task { await lancer(avecAssistant: false) } }.disabled(envoi)
            }
            Section {
                NavigationLink("Préparer un message à une famille") { EcranPreparerMessage(modele: modele) }
            }
            if let r = reponse {
                Section("Réponse") {
                    Text(Assistant.texteReponse(r)).accessibilityAddTraits(.updatesFrequently)
                    Text(Assistant.mention(r)).font(.footnote).foregroundStyle(.secondary)
                }
                Section(Assistant.resume(r)) {
                    ForEach(r.sources) { s in
                        let (titre, extrait) = Assistant.lignesSource(s)
                        VStack(alignment: .leading) {
                            Text(titre).font(.headline)
                            if !extrait.isEmpty { Text(extrait).foregroundStyle(.secondary) }
                        }
                    }
                }
            }
        }
        .navigationTitle("Assistant")
        .masqueSiCapture()
    }

    @MainActor
    private func lancer(avecAssistant: Bool) async {
        tente = true
        guard Assistant.erreur(question) == nil else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let c = Assistant.corps(question)
            reponse = avecAssistant ? try await modele.client!.questionDocuments(c) : try await modele.client!.rechercherDocuments(c)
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
let ecranAssistant = EcranDeclare(.assistant) { EcranAssistant(modele: $0.modele) }
#endif
