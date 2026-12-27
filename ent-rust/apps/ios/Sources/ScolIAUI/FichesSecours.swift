#if os(iOS)
import CryptoKit
import Foundation
import ScolIACore
import Security
import SwiftUI

// Santé (socle 34, SAN-223) : fiches d'urgence hors ligne d'une sortie, pour l'encadrant, miroir de `FichesSecours.kt`. Rien
// n'est ajouté à la réponse du serveur ; filigrane nominatif ; contenu masqué hors premier plan (`RacineScolIA`).

/// AES-GCM (CryptoKit) avec une clé au Keychain `WhenUnlockedThisDeviceOnly` : ni iCloud, ni sauvegarde, ni autre appareil.
public struct ChiffreFichesKeychain: ChiffreFiches {
    public init() {}

    private var requete: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: "fr.scolia.mobile.sante",
         kSecAttrAccount as String: "fiches"]
    }

    private func cleExistante() -> SymmetricKey? {
        var q = requete
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var res: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &res) == errSecSuccess, let d = res as? Data else { return nil }
        return SymmetricKey(data: d)
    }

    public func chiffrer(_ clair: Data) throws -> Data {
        let cle: SymmetricKey
        if let c = cleExistante() {
            cle = c
        } else {
            cle = SymmetricKey(size: .bits256)
            var q = requete
            q[kSecValueData as String] = cle.withUnsafeBytes { Data($0) }
            q[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            guard SecItemAdd(q as CFDictionary, nil) == errSecSuccess else { throw ErreurApi.format }
        }
        guard let scelle = try AES.GCM.seal(clair, using: cle).combined else { throw ErreurApi.format }
        return scelle
    }

    public func dechiffrer(_ donnees: Data) throws -> Data {
        guard let cle = cleExistante() else { throw ErreurApi.format }
        return try AES.GCM.open(AES.GCM.SealedBox(combined: donnees), using: cle)
    }

    public func detruireCle() { SecItemDelete(requete as CFDictionary) }
}

/// Bouton de remise (tracée par le serveur) : sur un geste explicite seulement.
struct TelechargerFichesSecours: View {
    let modele: AppModele
    let sortieId: String
    @State private var message: String?
    @State private var occupe = false

    var body: some View {
        VStack(alignment: .leading) {
            Button("Garder les fiches d'urgence (hors ligne)") { Task { await telecharger() } }
                .buttonStyle(.bordered)
                .disabled(occupe)
                .accessibilityIdentifier("fiches-telecharger-\(sortieId)")
            if let m = message { Text(m).font(.footnote) }
        }
    }

    private func telecharger() async {
        occupe = true
        message = nil
        defer { occupe = false }
        do {
            message = try await modele.telechargerFiches(sortieId)
                ? "Fiches gardées sur ce téléphone."
                : "Aucune fiche gardée : la sortie est terminée depuis trop longtemps."
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            message = "Pas de réseau : les fiches se téléchargent avant de perdre la connexion."
        } catch {
            message = error.localizedDescription
            // Volet clos, sortie passée, encadrement retiré : ce qui est gardé est revérifié.
            await modele.verifierFiches()
        }
    }
}

/// Les sorties dont les fiches sont sur le téléphone ; rien quand il n'y en a pas. Une section de la liste appelante.
struct FichesSecoursGardees: View {
    let modele: AppModele
    @State private var tic = 0

    var body: some View {
        let _ = (tic, modele.versionFiches)
        let sorties = modele.coffreFiches.liste(modele.prefixeFiches())
        if !sorties.isEmpty {
            Section("Fiches d'urgence sur ce téléphone") {
                // L'heure d'effacement s'applique aussi pendant que l'écran est ouvert.
                Text(FichesSecoursRegles.mention).font(.footnote).task {
                    while !Task.isCancelled {
                        try? await Task.sleep(for: .seconds(30))
                        tic += 1
                    }
                }
                ForEach(sorties) { s in
                    NavigationLink {
                        EcranFichesSecours(modele: modele, sortie: s)
                    } label: {
                        Ligne(titre: s.titre, detail: "Effacées le \(FichesSecoursRegles.dateHeure(s.efface))", droite: nil)
                    }
                    .accessibilityIdentifier("fiches-ouvrir-\(s.sortieId)")
                }
            }
        }
    }
}

struct EcranFichesSecours: View {
    let modele: AppModele
    let sortie: SortieGardee
    @Environment(\.dismiss) private var fermer

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { _ in
            let _ = modele.versionFiches
            if let f = modele.coffreFiches.lire(sortie.sortieId) {
                List {
                    if let n = f.notePays { Section { Text(n).foregroundStyle(.red) } }
                    if let n = f.numerosPays {
                        Section("\(n.pays) : urgences") {
                            NumeroAppelable(numero: n.general)
                            ForEach(Array(n.services.enumerated()), id: \.offset) { _, s in
                                if s.count == 2 { NumeroAppelable(numero: s[1], libelle: s[0]) }
                            }
                        }
                    }
                    if f.fiches.isEmpty { Text("Aucun participant.") }
                    ForEach(f.fiches) { FicheDUnEleve(fiche: $0) }
                    Button("Effacer de ce téléphone", role: .destructive) {
                        modele.effacerFiches(sortie.sortieId)
                        fermer()
                    }
                }
                // Filigrane nominatif, au-dessus du contenu, sans capter les gestes ni être lu par VoiceOver.
                .overlay { Filigrane(texte: f.fiches.first?.filigrane ?? "") }
            } else {
                Text("Ces fiches ont été effacées.")
            }
        }
        .navigationTitle(sortie.titre)
    }
}

private struct Filigrane: View {
    let texte: String

    var body: some View {
        VStack {
            ForEach(0..<6, id: \.self) { _ in
                Spacer()
                Text(texte).font(.footnote).rotationEffect(.degrees(-20)).opacity(0.18).lineLimit(1).minimumScaleFactor(0.5)
                Spacer()
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct NumeroAppelable: View {
    let numero: String
    var libelle = ""
    @Environment(\.openURL) private var ouvrir

    var body: some View {
        Button(libelle.isEmpty ? numero : "\(libelle) : \(numero)") {
            if let u = URL(string: QuiAppeler.lienTel(numero)) { ouvrir(u) }
        }
        .buttonStyle(.borderless)
    }
}

/// `2014-03-05` devient `05/03/2014`.
private func dateCourte(_ iso: String) -> String {
    let d = iso.prefix(10).split(separator: "-")
    return d.count == 3 ? "\(d[2])/\(d[1])/\(d[0])" : iso
}

private struct FicheDUnEleve: View {
    let fiche: FicheSecours

    var body: some View {
        Section(fiche.prenom + " " + fiche.nom + (fiche.classe.map { " · \($0)" } ?? "")) {
            Text(fiche.filigrane).font(.footnote)
            if let d = fiche.dateNaissance { Text("Né(e) le \(dateCourte(d))") }
            if let c = fiche.consigneDirection { Text(c).foregroundStyle(.red) }
            if let c = fiche.soinsSuspendus { Text(c).foregroundStyle(.red) }
            ForEach(fiche.consignes) { Text("• \($0.libelle)") }
            if let c = fiche.conduiteATenir { Text(c) }
            ForEach(fiche.trousses) { t in Text(trousse(t)) }
            if !fiche.adultesFormes.isEmpty { Text("Adultes formés au geste : " + fiche.adultesFormes.joined(separator: ", ")) }
            Text("À joindre").font(.subheadline.bold())
            if fiche.joignables.isEmpty { Text("Aucune personne à joindre.") }
            ForEach(fiche.joignables) { j in
                VStack(alignment: .leading) {
                    Ligne(titre: j.nom, detail: j.relation, droite: j.peutRecuperer ? "Peut le récupérer" : nil)
                    ForEach([j.telephone, j.telephone2].compactMap { $0 }.filter { !$0.isEmpty }, id: \.self) { NumeroAppelable(numero: $0) }
                }
            }
            Text("Urgences").font(.subheadline.bold())
            ForEach(fiche.numeros, id: \.numero) { NumeroAppelable(numero: $0.numero, libelle: $0.libelle) }
            if !fiche.consigneGenerale.isEmpty { Text(fiche.consigneGenerale).font(.footnote) }
        }
    }

    private func trousse(_ t: TrousseSecours) -> String {
        var s = "Trousse : \(t.lieu)"
        if t.porteeParEleve { s += " (portée par l'élève)" }
        s += " · \(t.conservation) · \(t.etat)"
        if let p = t.peremption { s += " · péremption \(dateCourte(p))" }
        return s
    }
}

/// Sur l'écran de connexion : accès sans session quand le réseau manque, derrière le verrou de l'appareil.
struct AccesFichesSecours: View {
    let modele: AppModele

    var body: some View {
        let _ = modele.versionFiches
        if !modele.coffreFiches.liste(modele.prefixeFiches()).isEmpty {
            Section {
                Button("Fiches d'urgence gardées (sans réseau)") {
                    // Données de santé sans session : sans code sur l'appareil, rien ne s'ouvre.
                    Task { if !Verrou.appareilSansCode(), await Verrou.deverrouiller() { modele.fichesHorsSession = true } }
                }
                .accessibilityIdentifier("fiches-hors-session")
            }
        }
    }
}

struct EcranFichesHorsSession: View {
    let modele: AppModele

    var body: some View {
        NavigationStack {
            List {
                FichesSecoursGardees(modele: modele)
                let _ = modele.versionFiches
                if modele.coffreFiches.liste(modele.prefixeFiches()).isEmpty { Text("Aucune fiche sur ce téléphone.") }
            }
            .navigationTitle("Fiches d'urgence")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Retour") { modele.fichesHorsSession = false } }
            }
        }
    }
}
#endif
