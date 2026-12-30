import SwiftUI
import ScolIACore

/// « Prévenir d'une absence », aujourd'hui ou à venir. Le serveur décide des droits et du motif.
struct SectionPrevenirAbsence: View {
    let modele: AppModele
    let eleveId: String
    let prenom: String
    let recharger: () -> Void

    @State private var ouvert = false
    @State private var motifs: [MotifAccueil] = []
    @State private var debut = Date()
    @State private var fin = Date()
    @State private var motif = ""
    @State private var commentaire = ""
    @State private var erreur: String?
    @State private var envoi = false
    @State private var fait = false

    private var corps: DeclarationFamilleBody? {
        DeclarationFamille.corps(eleveId: eleveId, debut: Internat.jourIso(debut), fin: Internat.jourIso(fin), motif: motif, commentaire: commentaire)
    }

    var body: some View {
        Section {
            Button("Prévenir d'une absence") { fait = false; erreur = nil; ouvert = true }
            if fait { Text("L'établissement est prévenu.") }
        }
        .sheet(isPresented: $ouvert) {
            NavigationStack {
                Form {
                    DatePicker("Premier jour", selection: $debut, displayedComponents: .date)
                    DatePicker("Dernier jour", selection: $fin, displayedComponents: .date)
                    Picker("Motif", selection: $motif) {
                        Text("Choisir").tag("")
                        ForEach(motifs, id: \.code) { Text($0.libelle).tag($0.code) }
                    }
                    TextField("Précision (facultatif)", text: $commentaire, axis: .vertical).lineLimit(2...5)
                    if let e = erreur { MessageErreur(texte: e) }
                }
                .navigationTitle("Absence de \(prenom)")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Annuler") { ouvert = false } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Envoyer") { envoyer() }.disabled(corps == nil || envoi)
                    }
                }
                .task {
                    do { motifs = try await modele.client!.motifsFamille() }
                    catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
                    catch { erreur = error.localizedDescription }
                }
            }
        }
    }

    private func envoyer() {
        guard let b = corps else { return }
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer(DeclarationFamille.intention(b), famille: "declarer:\(eleveId):") { k in
                    try await modele.client!.declarerAbsenceFamille(b, cle: k)
                }
                ouvert = false
                fait = true
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
