#if os(iOS)
import ScolIACore
import SwiftUI

let ecranProcurations = EcranDeclare(.procurations) { EcranProcurations(modele: $0.modele) }

private func jourDAujourdHui() -> String {
    let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: Date())
    return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
}

/// Famille : procurations temporaires (socle 4, A5), miroir de `Procurations.kt`. Demander, suivre, retirer (effet immédiat).
/// Lecture directe, rien sur l'appareil ; demande et retrait confirmés.
struct EcranProcurations: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in ProcurationsEnfant(modele: modele, enfant: enfant) }
            .navigationTitle("Procurations")
            .masqueSiCapture()
    }
}

private struct ProcurationsEnfant: View {
    let modele: AppModele
    let enfant: EnfantFamille
    @State private var saisie = SaisieProcuration()
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?
    @State private var version = 0
    @State private var aRevoquer: Procuration?

    var body: some View {
        Form {
            Section {
                Text("Confier pour trois mois au plus les actes du quotidien. Le secrétariat vérifie avant que cela vaille.").font(Academie.police(.subheadline))
                if let i = info { Text(i) }
                if let e = erreur { MessageErreur(texte: e) }
            }
            Section("Nouvelle demande pour \(enfant.prenom)") {
                TextField("Prénom de la personne", text: $saisie.prenom)
                TextField("Nom de la personne", text: $saisie.nom)
                TextField("Téléphone (facultatif)", text: $saisie.telephone).keyboardType(.phonePad)
                TextField("Lien avec l'enfant", text: $saisie.relation)
                TextField("Du (jj/mm/aaaa)", text: $saisie.du)
                TextField("Au (jj/mm/aaaa, trois mois au plus)", text: $saisie.au)
            }
            Section("Ce que la personne pourra faire") {
                ForEach(Procurations.droitsProposables(peutAutoriserSorties: enfant.peutAutoriserSorties ?? false), id: \.self) { d in
                    Toggle(Procurations.libelleDroit(d), isOn: Binding(
                        get: { saisie.droits.contains(d) },
                        set: { if $0 { saisie.droits.insert(d) } else { saisie.droits.remove(d) } }))
                }
                if tente, let m = Procurations.erreur(saisie, aujourdhui: jourDAujourdHui()) { Text(m).foregroundStyle(.red) }
                Button("Envoyer la demande") {
                    tente = true
                    if Procurations.erreur(saisie, aujourdhui: jourDAujourdHui()) == nil { confirmer = true }
                }
                .disabled(envoi)
                .accessibilityIdentifier("procuration-envoyer")
            }
            Section("Mes procurations") {
                Chargeur(modele: modele, cle: "procurations-\(version)", charger: {
                    Lecture(valeur: try await modele.client!.mesProcurations(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune procuration.") }
                    ForEach(liste) { p in
                        Ligne(titre: "\(p.prenom) \(p.nom) : \(p.eleveNom)",
                              detail: [Procurations.libelleStatut(p.statut), p.refusMotif, "du \(dateFr(p.du)) au \(dateFr(p.au))",
                                       p.droits.map(Procurations.libelleDroit).joined(separator: ", ")]
                                .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                        if Procurations.revocable(p) {
                            Button("Retirer", role: .destructive) { aRevoquer = p }.disabled(envoi)
                        }
                    }
                }
            }
        }
        .onAppear { if saisie == SaisieProcuration(), enfant.peutAutoriserSorties == true { saisie.droits = ["remise"] } }
        .confirmationDialog("Demander cette procuration ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("\(saisie.prenom) \(saisie.nom) pour \(enfant.prenom), du \(saisie.du) au \(saisie.au).")
        }
        .confirmationDialog("Retirer cette procuration ?", isPresented: Binding(get: { aRevoquer != nil }, set: { if !$0 { aRevoquer = nil } }),
                            titleVisibility: .visible, presenting: aRevoquer) { p in
            Button("Retirer \(p.prenom) \(p.nom)", role: .destructive) {
                agir("Procuration retirée.") {
                    try await modele.cles.executer("retrait-procuration:\(p.id)") { (k: String) in try await modele.client!.revoquerProcuration(p.id, cle: k) }
                }
            }
        } message: { p in
            Text("L'effet est immédiat pour \(p.eleveNom).")
        }
    }

    private func envoyer() {
        guard let corps = Procurations.corps(eleveId: enfant.id, saisie, aujourdhui: jourDAujourdHui()) else { return }
        agir("Demande envoyée au secrétariat.") {
            try await modele.cles.executer(Procurations.intention(corps)) { (k: String) in try await modele.client!.demanderProcuration(corps, cle: k) }
            saisie = SaisieProcuration()
            tente = false
        }
    }

    private func agir(_ message: String, _ action: @escaping @MainActor () async throws -> Void) {
        Task { @MainActor in
            envoi = true
            info = nil
            erreur = nil
            defer { envoi = false }
            do {
                try await action()
                info = message
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : l'action n'est peut-être pas passée. Vérifiez « Mes procurations » avant de recommencer."
                version += 1
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
