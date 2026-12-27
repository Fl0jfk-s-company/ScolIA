#if os(iOS)
import ScolIACore
import SwiftUI

/// Offres partenaires, miroir de `Partenariats.kt` : suivre les inscriptions, annuler après confirmation.
struct EcranPartenariats: View {
    let modele: AppModele
    @State private var erreur: String?
    @State private var aAnnuler: InscriptionPartenaire?

    var body: some View {
        Chargeur(modele: modele, cle: "partenariats", charger: {
            Lecture(valeur: try await modele.client!.partenariatsFamille(), horsLigne: false, horodatage: Date())
        }) { d, recharger in
            List {
                if let erreur { MessageErreur(texte: erreur) }
                if d.inscriptions.isEmpty { Text("Aucune inscription.") }
                ForEach(d.inscriptions) { i in
                    VStack(alignment: .leading) {
                        Text("\(i.eleve) : \(i.offre)").font(Academie.police(.headline))
                        Text("\(Partenariats.statut(i.statut)) · \(Partenariats.paiement(i.paiement))")
                        if let note = i.note, !note.isEmpty { Text(note).font(Academie.police(.footnote)) }
                        if Partenariats.annulable(i.statut) {
                            Button("Annuler l'inscription", role: .destructive) { aAnnuler = i }
                        }
                    }
                }
                let ouvertes = d.offres.map(\.offre).filter(\.ouverte)
                if !ouvertes.isEmpty {
                    Section("Offres ouvertes (inscription sur le web)") {
                        ForEach(ouvertes) { o in Text("\(o.titre) \(o.resume ?? "")") }
                    }
                }
            }
            .confirmationDialog(
                "Annuler l'inscription ?",
                isPresented: Binding(get: { aAnnuler != nil }, set: { if !$0 { aAnnuler = nil } }),
                titleVisibility: .visible,
                presenting: aAnnuler
            ) { i in
                Button("Confirmer", role: .destructive) { annuler(i.id, puis: recharger) }
                Button("Retour", role: .cancel) {}
            } message: { i in
                Text("\(i.eleve) : \(i.offre)")
            }
        }
        .navigationTitle("Offres partenaires")
    }

    private func annuler(_ id: String, puis recharger: @escaping () -> Void) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.client!.annulerPartenariat(id)
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
