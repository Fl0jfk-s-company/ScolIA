#if os(iOS)
import AVFoundation
import CoreImage.CIFilterBuiltins
import CryptoKit
import ScolIACore
import SwiftUI
import UIKit

let ecranSelf = EcranDeclare(.selfRestauration) { EcranSelf(modele: $0.modele) }
let ecranMonRepas = EcranDeclare(.monRepas) { EcranMonRepas(modele: $0.modele) }

// Self (socle 40, R10), miroir de `SelfRestauration.kt` : on scanne le QR ou la carte, l'appli dit ce que la liste du jour
// indique, garde le passage avec son heure et l'envoie ; la réponse du serveur complète. Sans réseau, la liste suffit.

private func sha256(_ s: String) -> String {
    SHA256.hash(data: Data(s.utf8)).map { String(format: "%02x", $0) }.joined()
}

private func heureParis() -> Int {
    var c = Calendar(identifier: .gregorian)
    c.timeZone = TimeZone(identifier: "Europe/Paris")!
    return c.component(.hour, from: Date())
}

struct EcranSelf: View {
    let modele: AppModele
    @State private var liste: ListeSelf?
    @State private var kind = "midi"
    @State private var nom: String?
    @State private var verdict: VerdictSelf?
    @State private var message: String?
    @State private var erreur: String?
    @State private var saisie = ""
    @State private var envoi = false
    @State private var scan = false
    @State private var attente = 0

    var body: some View {
        List {
            Section {
                if let services = liste?.services, services.count > 1 {
                    Picker("Service", selection: $kind) {
                        ForEach(services) { Text($0.libelle).tag($0.kind) }
                    }
                }
                Button("Scanner") { scan = true }.buttonStyle(.borderedProminent).frame(maxWidth: .infinity)
                if let e = erreur { MessageErreur(texte: e) }
            }
            if let v = verdict {
                Section {
                    Text(nom ?? "").font(.title2)
                    Text((v.vert ? "VERT · " : "ORANGE · ") + v.titre).font(.title3).bold().foregroundStyle(v.vert ? .green : .orange)
                    Text(v.message)
                    ForEach(v.consignes, id: \.self) { Text("⚠ \($0)").foregroundStyle(.red) }
                    if let m = message { Text(m) }
                }
            }
            if attente > 0 {
                Section {
                    Text("\(attente) passage(s) non envoyé(s).")
                    Button("Envoyer maintenant") { Task { await envoyer() } }.disabled(envoi)
                }
            }
            if let l = liste {
                Section("Sans carte") {
                    TextField("Nom de l'élève", text: $saisie).autocorrectionDisabled()
                    ForEach(SelfRestauration.chercher(l, saisie)) { e in
                        Button("\(SelfRestauration.nom(e)) \(e.classe ?? "")") { passer(badge: nil, eleveId: e.eleveId) }
                    }
                }
                Section { Text("Liste du jour : \(l.eleves.count) élève(s), effacée à la fin du jour.").font(.footnote).foregroundStyle(.secondary) }
            }
            Section { Button("Mettre à jour la liste") { Task { await telecharger() } } }
        }
        .navigationTitle("Self")
        .masqueSiCapture()
        .sheet(isPresented: $scan) {
            ScannerQR(consigne: "Caméra : visez le QR ou la carte de l'élève", formats: [.qr, .code39]) { code in
                scan = false
                passer(badge: code, eleveId: nil)
            }
            .ignoresSafeArea()
        }
        .task {
            modele.relireJournalSelf()
            if modele.journalSelf.purgerAnciens(Date()) > 0 {
                modele.enregistrerJournalSelf()
                erreur = "Des passages de plus de 48 heures ont été écartés : à saisir sur le web."
            }
            attente = modele.journalSelf.enAttente().count
            liste = modele.listeSelfGardee()
            kind = SelfRestauration.serviceParDefaut(liste, heure: heureParis())
            await telecharger()
            await envoyer()
        }
    }

    @MainActor
    private func passer(badge: String?, eleveId: String?) {
        if let l = liste {
            let eleve = badge.flatMap { SelfRestauration.trouver(l, $0, hacher: sha256) } ?? l.eleves.first { $0.eleveId == eleveId }
            nom = SelfRestauration.nom(eleve)
            verdict = SelfRestauration.verdict(l, eleve, kind: kind, attente: modele.journalSelf.enAttente(), hacher: sha256)
        } else {
            nom = "Passage gardé"
            verdict = VerdictSelf.sansListe
        }
        message = nil
        modele.journalSelf.noter(GesteSelf(id: UUID().uuidString.lowercased(), kind: kind, a: ISO8601DateFormatter().string(from: Date()), badge: badge, eleveId: eleveId))
        modele.enregistrerJournalSelf()
        attente = modele.journalSelf.enAttente().count
        saisie = ""
        Task { await envoyer() }
    }

    @MainActor
    private func envoyer() async {
        if envoi { return }
        envoi = true
        defer {
            modele.enregistrerJournalSelf()
            attente = modele.journalSelf.enAttente().count
            envoi = false
        }
        do {
            var r = try await modele.client!.envoyerGestesSelf(modele.journalSelf)
            // Un passage scanné pendant l'envoi part dans la foulée.
            while r.restants > 0 && r.envoyes + r.refuses > 0 { r = try await modele.client!.envoyerGestesSelf(modele.journalSelf) }
            if r.restants > 0 {
                message = "Sans réseau : \(r.restants) passage(s) gardé(s) sur le téléphone."
            } else if r.refuses > 0 {
                message = "Refusé par le serveur : \(r.motif ?? "")"
            } else if let d = r.dernier {
                message = (d.enregistre ? "Passage enregistré" : "Passage non enregistré")
                    + (d.verte ? " (vert)." : " (orange) : \(d.raisons.joined(separator: ", "))")
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func telecharger() async {
        erreur = nil
        do {
            let brut = try await modele.client!.getBrut(SelfRestauration.cheminListe)
            let l: ListeSelf = try modele.client!.decoder(brut)
            modele.garderListeSelf(brut, expireLe: l.expireLe)
            liste = l
            kind = SelfRestauration.serviceParDefaut(l, heure: heureParis())
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch let e as ErreurApi {
            if ClesIntention.incertaine(e) {
                erreur = liste == nil ? "Sans réseau et sans liste du jour." : "Sans réseau : liste déjà sur le téléphone."
            } else {
                // L'établissement ne permet pas (ou plus) la liste sur les téléphones.
                modele.effacerListeSelf()
                liste = nil
                erreur = e.localizedDescription
            }
        } catch {
            erreur = error.localizedDescription
        }
    }
}

struct EcranMonRepas: View {
    let modele: AppModele
    @State private var decalage = 0
    @State private var version = 0
    @State private var erreur: String?
    @State private var envoi = false
    private let aujourdhui = Cantine.aujourdhui()

    var body: some View {
        let s = Cantine.semaine(aujourdhui, decalage: decalage)
        List {
            Section {
                HStack {
                    Button("Semaine précédente") { decalage -= 1 }
                    Spacer()
                    Button("Semaine suivante") { decalage += 1 }
                }
                .buttonStyle(.bordered)
                Text(Cantine.libelleSemaine(s.debut)).font(.headline)
                if let e = erreur { MessageErreur(texte: e) }
            }
            Chargeur(modele: modele, cle: "mon-repas-\(s.debut)-\(version)", charger: {
                Lecture(valeur: try await modele.client!.monRepas(du: s.debut, au: s.fin), horsLigne: false, horodatage: Date())
            }) { repas, _ in
                if repas.isEmpty { Text("L'établissement n'ouvre pas la réservation au personnel, ou aucun service cette semaine.") }
                ForEach(repas, id: \.cleLigne) { r in
                    Section("\(Cantine.libelleJour(r.jour)) · \(r.service)") {
                        if r.servi { Text("Pris") } else if r.reservationId != nil { Text("Réservé") }
                        if r.peutReserver {
                            Button("Réserver") {
                                agir("mon-repas:\(r.activiteId):\(r.jour)") { k in
                                    try await modele.client!.reserverMonRepas(activiteId: r.activiteId, jour: r.jour, cle: k)
                                }
                            }
                            .disabled(envoi)
                        }
                        if let id = r.reservationId, r.peutAnnuler {
                            Button("Annuler", role: .destructive) {
                                agir("mon-repas-annule:\(id)") { k in try await modele.client!.annulerMonRepas(id, cle: k) }
                            }
                            .disabled(envoi)
                        }
                    }
                }
            }
        }
        .navigationTitle("Mon repas au self")
        .masqueSiCapture()
    }

    @MainActor
    private func agir(_ intention: String, _ action: @escaping (String) async throws -> Void) {
        envoi = true
        erreur = nil
        Task {
            defer { envoi = false; version += 1 }
            do {
                try await modele.cles.executer(intention) { (k: String) async throws -> Void in try await action(k) }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private extension MonRepas {
    var cleLigne: String { "\(activiteId)|\(jour)" }
}

private extension VerdictSelf {
    static var sansListe: VerdictSelf { VerdictSelf.indication("Pas de liste du jour", "Le serveur vérifiera à l'envoi.") }
}

/// QR du jour de l'élève, à présenter au self. Gardé chiffré quelques jours : il s'affiche sans réseau.
struct MonQrRepas: View {
    let modele: AppModele
    @State private var liste: [QrRepas] = []
    @State private var ouvert = false

    var body: some View {
        // Une vue toujours présente : sans elle, `.task` ne part jamais tant que la liste est vide.
        VStack(alignment: .leading) {
            if let qr = SelfRestauration.qrDuJour(liste, Cantine.aujourdhui()) {
                Button(ouvert ? "Masquer mon QR du self" : "Mon QR du self") { ouvert.toggle() }
                if ouvert, let image = imageQr(qr.charge) {
                    Image(uiImage: image).interpolation(.none).resizable().scaledToFit()
                        .accessibilityLabel("Mon QR pour le self")
                        .masqueSiCapture()
                    Text("Valable aujourd'hui seulement.").font(.footnote).foregroundStyle(.secondary)
                }
            }
        }
        // Sans QR du jour, la rangée reste (pour `.task`) mais ne dessine pas de carte vide.
        .listRowBackground(SelfRestauration.qrDuJour(liste, Cantine.aujourdhui()) == nil ? Color.clear : Color(.secondarySystemGroupedBackground))
        .task { await charger() }
    }

    private func imageQr(_ texte: String) -> UIImage? {
        let filtre = CIFilter.qrCodeGenerator()
        filtre.message = Data(texte.utf8)
        guard let sortie = filtre.outputImage?.transformed(by: CGAffineTransform(scaleX: 10, y: 10)),
              let cg = CIContext().createCGImage(sortie, from: sortie.extent) else { return nil }
        return UIImage(cgImage: cg)
    }

    @MainActor
    private func charger() async {
        if let gardes = modele.qrRepasGardes() { liste = gardes }
        do {
            let brut = try await modele.client!.getBrut(SelfRestauration.cheminQr)
            liste = try modele.client!.decoder(brut)
            modele.garderQrRepas(brut)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            // Sans réseau : les codes déjà gardés restent utilisables.
        }
    }
}
#endif
