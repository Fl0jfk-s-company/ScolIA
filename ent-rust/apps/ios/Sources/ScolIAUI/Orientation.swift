#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Orientation (socle 37, lot OR2), miroir de `Orientation.kt` : mes activités d'orientation (forum, immersion,
/// intervention…) et pointage de la présence des élèves par l'encadrant. Plan, public, intervenants et bilan restent
/// sur le web (D-003).
struct EcranOrientation: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "orientation", charger: { direct(try await modele.client!.mesActivitesOrientation()) }) { liste, _ in
            if liste.isEmpty {
                Text("Aucune activité d'orientation ne vous est confiée pour le moment.").padding()
            } else {
                List(liste) { a in
                    NavigationLink(destination: DetailOrientation(modele: modele, activite: a)) {
                        Ligne(
                            titre: a.titre,
                            detail: "\(Orientation.plage(a.debut, a.fin))\(a.lieu.map { " · \($0)" } ?? "") · \(Orientation.libelleEtat(a.etat))"
                        )
                    }
                }
            }
        }
        .navigationTitle("Orientation")
    }
}

private struct DetailOrientation: View {
    let modele: AppModele
    let activite: ActiviteOrientation
    @State private var rechargement = 0
    @State private var envoi = false
    @State private var erreur: String?

    private func pointer(_ p: ParticipantOrientation, _ presence: String) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer(Orientation.intention(activite: activite.id, eleve: p.eleveId, presence: presence)) { k in
                    try await modele.client!.pointerOrientation(activite: activite.id, eleve: p.eleveId, presence: presence, cle: k)
                }
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "La connexion a échoué : le pointage n'est peut-être pas parti. Touchez de nouveau le même bouton (il ne sera pas enregistré deux fois)."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(activite.titre).font(.title2)
            Text("\(Orientation.plage(activite.debut, activite.fin))\(activite.lieu.map { " · \($0)" } ?? "")")
            Text(Orientation.libelleEtat(activite.etat)).font(.subheadline)
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "orientation-\(activite.id)-\(rechargement)", charger: { direct(try await modele.client!.participantsOrientation(activite.id)) }) { liste, _ in
                if liste.isEmpty {
                    Text("Aucun participant : les élèves apparaissent après la publication de l'activité.")
                } else {
                    List {
                        Section(Orientation.avancement(liste)) {
                            ForEach(liste) { p in
                                VStack(alignment: .leading, spacing: 6) {
                                    Ligne(
                                        titre: "\(p.prenom) \(p.nom)",
                                        detail: "\(p.classe ?? "Classe inconnue") · \(Orientation.libelleInscription(p.inscription)) · \(Orientation.libellePresence(p.presence))"
                                    )
                                    if Orientation.peutPointer(activite, p) {
                                        HStack {
                                            ForEach(Orientation.presences, id: \.self) { v in
                                                Button(Orientation.libellePresence(v)) { pointer(p, v) }
                                                    .buttonStyle(.bordered)
                                                    .disabled(envoi || p.presence == v)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(.horizontal)
        .navigationTitle("Activité")
    }
}
#endif
