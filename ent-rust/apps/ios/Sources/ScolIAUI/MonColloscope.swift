#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Mon colloscope » (une ligne dans `RegistreEcrans`).
let ecranMonColloscope = EcranDeclare(.monColloscope) { EcranMonColloscope(modele: $0.modele) }

/// Mon colloscope (socle 51, PBA4), miroir de `MonColloscope.kt` : la prochaine colle, les colles du trinôme (créneau, colleur,
/// salle, report), ma note et mon appréciation une fois la colle faite, mes crédits. Lecture seule ; jamais les notes des camarades.
/// Le serveur juge tout ; aucun cache hors ligne.
struct EcranMonColloscope: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mon-colloscope", charger: { direct(try await modele.client!.monColloscope()) }) { r, _ in
                if r.colles.isEmpty {
                    Section {
                        Text("Aucune colle dans ton colloscope pour le moment.")
                        Text("Le colloscope apparaît ici quand l'établissement l'a publié.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                    }
                }
                Section {
                    let t = MonColloscope.trinome(r)
                    if !t.isEmpty { Text(t) }
                    Text(MonColloscope.libelleCredits(r.credits)).font(Academie.police(.headline))
                    if let p = MonColloscope.prochaine(r.colles, maintenant: Date()) {
                        Ligne(titre: "Prochaine colle", detail: "\(MonColloscope.libelleJour(MonColloscope.jourDe(p))) · \(MonColloscope.titre(p))")
                    }
                }
                ForEach(MonColloscope.parJour(r.colles)) { j in
                    Section(j.libelle) {
                        ForEach(j.colles) { c in CarteColle(colle: c) }
                    }
                }
            }
        }
        .navigationTitle("Mon colloscope")
        .masqueSiCapture()
    }
}

private struct CarteColle: View {
    let colle: MaColle

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Ligne(titre: MonColloscope.titre(colle), detail: MonColloscope.detail(colle), droite: MonColloscope.libelleEtat(colle.etat))
            if let m = MonColloscope.motif(colle) { Text("Motif : \(m)").font(Academie.police(.footnote)) }
            let note = MonColloscope.libelleNote(colle)
            if !note.isEmpty { Text(note).font(Academie.police(.headline)) }
            if colle.etat == "faite", let a = colle.appreciation, !a.trimmingCharacters(in: .whitespaces).isEmpty { Text(a).font(Academie.police(.footnote)) }
        }
    }
}
#endif
