#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 13 : mes punitions et, pour la vie scolaire, celles à suivre.

let ecranMesPunitions = EcranDeclare(.mesPunitions) { EcranMesPunitions(modele: $0.modele, suivi: $0.espace.suitRetenues) }

private struct PunitionChoisie: Equatable {
    let id: String
    let nom: String
}

struct EcranMesPunitions: View {
    let modele: AppModele
    let suivi: Bool
    @State private var version = 0
    @State private var erreur: String?
    @State private var aConfirmer: PunitionChoisie?

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            if suivi {
                Chargeur(modele: modele, cle: "punitions-suivre#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.punitionsASuivre(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if !liste.isEmpty { Text("Retenues à suivre").font(.headline) }
                    ForEach(liste) { p in
                        VStack(alignment: .leading) {
                            Text("\(p.eleveNom) · \(MesPunitions.libelleEtat(p.etat)) · donnée le \(Individu.dateHeure(p.donneeLe))")
                            Button("Marquer faite") { aConfirmer = PunitionChoisie(id: p.punitionId, nom: p.eleveNom) }
                                .buttonStyle(.borderless)
                        }
                    }
                }
            }
            Chargeur(modele: modele, cle: "punitions-miennes#\(version)", charger: {
                Lecture(valeur: try await modele.client!.mesPunitions(), horsLigne: false, horodatage: Date())
            }) { liste, _ in
                Text("Données par moi").font(.headline)
                if liste.isEmpty { Text("Aucune punition donnée.") }
                ForEach(MesPunitions.trier(liste)) { p in
                    VStack(alignment: .leading) {
                        Text("\(p.eleveNom) · \(p.typeLibelle)").font(.subheadline.bold())
                        Text([MesPunitions.libelleEtat(p.etat), p.echeance.map { "pour le \(NotesFrais.jour($0))" }, p.seanceLieu].compactMap { $0 }.joined(separator: " · "))
                        if let m = p.motifFamille { Text(m) }
                        if let t = p.travail { Text("Travail : \(t)") }
                        if MesPunitions.peutMarquerFaite(p.etat) {
                            Button("Marquer faite") { aConfirmer = PunitionChoisie(id: p.id, nom: p.eleveNom) }
                                .buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes punitions")
        .masqueSiCapture()
        .confirmationDialog("Punition faite ?", isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
                            titleVisibility: .visible, presenting: aConfirmer) { p in
            Button("Marquer faite") { Task { await marquer(p) } }
            Button("Annuler", role: .cancel) {}
        } message: { p in Text(p.nom) }
    }

    @MainActor
    private func marquer(_ p: PunitionChoisie) async {
        erreur = await executerGeste(modele, coupure: MesPunitions.messageCoupure) {
            try await modele.cles.executer("punition-faite:\(p.id)") { (k: String) in try await modele.client!.marquerPunitionFaite(p.id, cle: k) }
        }
        version += 1
    }
}
#endif
