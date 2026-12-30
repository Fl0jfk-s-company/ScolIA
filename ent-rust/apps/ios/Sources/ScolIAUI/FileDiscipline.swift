#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranFileDiscipline = EcranDeclare(.fileDiscipline) { EcranFileDiscipline(modele: $0.modele) }

/// Discipline (socle 13, D11), miroir de `FileDiscipline.kt` : la file des incidents ouverts de la vie scolaire, gravité
/// immédiate d'abord (ordre du serveur), et la prise en charge après confirmation. Aucun nom d'élève ni texte de faits.
struct EcranFileDiscipline: View {
    let modele: AppModele
    @State private var version = 0
    @State private var choisie: LigneFile?
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?
    @State private var alerte: AlerteVigilance?
    @State private var confirmerAlerte = false
    @State private var aClore: AlerteVigilance?
    @State private var choisirSuite = false

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "discipline-file#\(version)", charger: { direct(try await modele.client!.fileDiscipline()) }) { l, recharger in
                Text(FileDiscipline.resume(l)).font(Academie.police(.subheadline))
                ForEach(l) { i in
                    HStack {
                        Ligne(titre: FileDiscipline.titre(i), detail: FileDiscipline.detail(i))
                        if FileDiscipline.prenable(i) {
                            Spacer()
                            Button("Prendre") { erreur = nil; info = nil; choisie = i; confirmer = true }.buttonStyle(.bordered)
                        }
                    }
                }
                Button("Actualiser") { recharger() }
            }
            Chargeur(modele: modele, cle: "discipline-vigilance#\(version)", charger: { direct(try await modele.client!.alertesVigilance()) }) { l, _ in
                if !l.isEmpty {
                    Section("Vigilance") {
                        Text(Vigilance.resume(l)).font(Academie.police(.subheadline))
                        ForEach(l) { a in
                            VStack(alignment: .leading, spacing: 8) {
                                Ligne(titre: Vigilance.titre(a), detail: Vigilance.detail(a))
                                HStack {
                                    if Vigilance.prenable(a) {
                                        Button("Prendre") { erreur = nil; info = nil; alerte = a; confirmerAlerte = true }.buttonStyle(.bordered)
                                    }
                                    Button("Clore") { erreur = nil; info = nil; aClore = a; choisirSuite = true }.buttonStyle(.bordered)
                                }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("File discipline")
        .masqueSiCapture()
        .confirmationDialog(choisie.map { FileDiscipline.question($0) } ?? "", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Prendre en charge") { if let i = choisie { Task { await prendre(i) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("L'incident vous est attribué ; les suites se décident sur le web.")
        }
        .confirmationDialog("Prendre en charge cette alerte ?", isPresented: $confirmerAlerte, titleVisibility: .visible) {
            Button("Prendre en charge") {
                if let a = alerte {
                    Task { await gesteAlerte("Alerte prise en charge.", Vigilance.intentionPrise(a.id)) { k in try await modele.client!.prendreEnChargeAlerte(a.id, cle: k) } }
                }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(alerte.map { "\(Vigilance.titre($0))\n\(Vigilance.detail($0))" } ?? "")
        }
        .confirmationDialog("Clore avec quelle suite ?", isPresented: $choisirSuite, titleVisibility: .visible) {
            ForEach(Vigilance.suites, id: \.code) { suite in
                Button(suite.libelle) {
                    if let a = aClore {
                        Task { await gesteAlerte("Alerte close.", Vigilance.intentionCloture(a.id)) { k in try await modele.client!.cloreAlerte(a.id, suite: suite.code, cle: k) } }
                    }
                }
            }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func gesteAlerte(_ message: String, _ intention: String, _ geste: @escaping (String) async throws -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false; alerte = nil; aClore = nil }
        do {
            try await modele.cles.executer(intention) { (k: String) in try await geste(k) }
            info = message
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = "La connexion a échoué : actualisez avant de recommencer."
            version += 1
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }

    @MainActor
    private func prendre(_ i: LigneFile) async {
        envoi = true
        erreur = nil
        defer { envoi = false; choisie = nil }
        do {
            try await modele.cles.executer(FileDiscipline.intention(i.id)) { (k: String) in try await modele.client!.prendreEnChargeIncident(i.id, cle: k) }
            info = "Incident \(i.numero) pris en charge."
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = FileDiscipline.messageCoupure
            version += 1
        } catch {
            // Déjà pris par un collègue, droit insuffisant : message du serveur, puis file relue.
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
