#if os(iOS)
import ScolIACore
import SwiftUI

let ecranInternatInstallation = EcranDeclare(.internatInstallation) { EcranInternatInstallation(modele: $0.modele) }

// « Internat : installation et bilan » (socle 41, famille), miroir d'`InternatInstallation.kt` : réserver, déplacer ou
// annuler le créneau d'installation de l'interne, lire le bilan de la semaine publié par l'internat. Le serveur juge tout
// (lien, fenêtre, places, créneau passé). Rien en cache hors ligne ; les vœux de cohabitation restent sur le web.

struct EcranInternatInstallation: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "internat-installation", charger: {
                Lecture(valeur: InternatInstallation.trier(try await modele.client!.installationsFamille()), horsLigne: false, horodatage: Date())
            }) { l, recharger in
                if l.isEmpty { Text(InternatInstallation.aucuneInstallation) }
                ForEach(l) { InstallationEnfant(modele: modele, i: $0, recharger: recharger) }
            }
            Section("Bilan de la semaine") {
                AvecEnfants(modele: modele) { enfant in BilansEnfant(modele: modele, enfant: enfant) }
            }
            Section { Text(InternatInstallation.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Internat : installation")
        .masqueSiCapture()
    }
}

private struct InstallationEnfant: View {
    let modele: AppModele
    let i: InstallationFamille
    let recharger: () -> Void
    @State private var choix: CreneauInstallation?
    @State private var annuler = false
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        Section("\(i.prenom) · \(i.creneaux.titre)") {
            if let lieu = i.creneaux.lieu, !lieu.isEmpty { Text("Lieu : \(lieu)") }
            Text(InternatInstallation.etat(i))
            if let e = erreur { MessageErreur(texte: e) }
            if let m = message { Text(m) }
            if InternatInstallation.active(i.reservation) {
                Button("Annuler la réservation", role: .destructive) { annuler = true }.disabled(envoi)
            }
            ForEach(InternatInstallation.proposables(i)) { c in
                let sien = InternatInstallation.estLeSien(i, c)
                Button(InternatInstallation.libelleCreneau(c) + (sien ? " (votre créneau)" : " · \(c.restantes ?? 0) place(s)")) { choix = c }
                    .disabled(envoi || sien)
            }
        }
        .confirmationDialog(
            InternatInstallation.active(i.reservation) ? "Déplacer l'installation ?" : "Réserver ce créneau ?",
            isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }), titleVisibility: .visible
        ) {
            Button("Confirmer") { if let c = choix { Task { await reserver(c) } } }
        } message: {
            if let c = choix { Text("\(i.prenom) : \(InternatInstallation.libelleCreneau(c)). Le serveur vérifie la fenêtre de réservation et les places.") }
        }
        .confirmationDialog("Annuler la réservation ?", isPresented: $annuler, titleVisibility: .visible) {
            Button("Annuler la réservation", role: .destructive) { Task { await annulerReservation() } }
        } message: {
            if let r = i.reservation { Text("\(i.prenom) : \(InternatInstallation.libelleReservation(r)). \(InternatInstallation.consequenceAnnulation(i))") }
        }
    }

    @MainActor
    private func reserver(_ c: CreneauInstallation) async {
        let corps = ReservationInstallationSaisie(campagneId: i.creneaux.campagneId, eleveId: i.eleveId, jour: c.jour, debut: c.debut)
        await agir(InternatInstallation.reserve) {
            _ = try await modele.cles.executer(InternatInstallation.intentionReserver(corps), famille: InternatInstallation.familleReserver(i.eleveId)) { (k: String) async throws -> ReservationInstallation in
                try await modele.client!.reserverInstallation(corps, cle: k)
            }
        }
    }

    @MainActor
    private func annulerReservation() async {
        guard let r = i.reservation else { return }
        await agir(InternatInstallation.annule) {
            _ = try await modele.cles.executer(InternatInstallation.intention("annuler", r.id)) { (k: String) async throws -> ReservationInstallation in
                try await modele.client!.annulerInstallation(r.id, cle: k)
            }
        }
    }

    @MainActor
    private func agir(_ succes: String, _ action: () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; choix = nil }
        do {
            try await action()
            message = succes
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

private struct BilansEnfant: View {
    let modele: AppModele
    let enfant: EnfantFamille

    var body: some View {
        Chargeur(modele: modele, cle: "internat-bilans-\(enfant.id)", charger: {
            Lecture(valeur: InternatInstallation.ordonnerBilans(try await modele.client!.bilansInternatFamille(enfant.id)), horsLigne: false, horodatage: Date())
        }) { bilans, _ in
            if bilans.isEmpty { Text(InternatInstallation.aucunBilan) }
            ForEach(bilans.prefix(8)) { b in
                VStack(alignment: .leading) {
                    Text(InternatInstallation.titreBilan(b)).font(Academie.police(.headline))
                    ForEach(Array((b.lignes ?? []).enumerated()), id: \.offset) { _, l in
                        Ligne(titre: InternatInstallation.libelleNature(l.nature), detail: l.texte)
                    }
                }
            }
        }
    }
}
#endif
