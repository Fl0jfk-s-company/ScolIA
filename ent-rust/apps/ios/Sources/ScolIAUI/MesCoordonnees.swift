#if os(iOS)
import ScolIACore
import SwiftUI

let ecranMesCoordonnees = EcranDeclare(.mesCoordonnees) { EcranMesCoordonnees(modele: $0.modele) }

// « Mes coordonnées » (socle 4, A2, famille et élève), miroir de `MesCoordonnees.kt` (Android) : lire, ajouter, remplacer, régler
// les usages et retirer ses coordonnées. Le serveur juge tout (format, normalisation, vérification, droits). Données personnelles :
// lues à chaque ouverture, jamais en cache.

private enum Geste: Identifiable {
    case ajout
    case valeur(Coordonnee)
    case usages(Coordonnee)

    var id: String {
        switch self {
        case .ajout: return "ajout"
        case .valeur(let c): return "valeur-\(c.id)"
        case .usages(let c): return "usages-\(c.id)"
        }
    }
}

struct EcranMesCoordonnees: View {
    let modele: AppModele
    @State private var geste: Geste?
    @State private var retrait: Coordonnee?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-coordonnees", charger: {
                Lecture(valeur: try await modele.client!.mesCoordonnees(), horsLigne: false, horodatage: Date())
            }) { lues, recharger in
                Group {
                    Section {
                        if let e = erreur { MessageErreur(texte: e) }
                        if let m = message { Text(m) }
                        if lues.adressesMasquees { Text("Les adresses postales ne sont pas affichées pour ce compte.").font(.footnote) }
                        let v = MesCoordonnees.enVigueur(lues.coordonnees)
                        if v.isEmpty { Text(MesCoordonnees.aucune) }
                        ForEach(v) { c in
                            VStack(alignment: .leading, spacing: 4) {
                                Ligne(titre: MesCoordonnees.libelleType(c.type_) + (c.libelle.flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""),
                                      detail: MesCoordonnees.libelleVerification(c), droite: c.valeur)
                                if !c.usages.isEmpty { Text(c.usages.map(MesCoordonnees.libelleUsage).joined(separator: " · ")).font(.caption) }
                                Button("Modifier la valeur") { geste = .valeur(c) }.disabled(envoi)
                                Button("Choisir les usages") { geste = .usages(c) }.disabled(envoi)
                                Button("Retirer", role: .destructive) { retrait = c }.disabled(envoi)
                            }
                        }
                        Button("Ajouter une coordonnée") { geste = .ajout }.disabled(envoi)
                    }
                    Section { Text(MesCoordonnees.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
                }
                .sheet(item: $geste) { g in
                    FeuilleCoordonnee(modele: modele, geste: g, envoi: envoi) { ok, action in Task { await agir(ok, recharger, action) } }
                }
                .confirmationDialog("Retirer cette coordonnée ?", isPresented: Binding(get: { retrait != nil }, set: { if !$0 { retrait = nil } }), titleVisibility: .visible) {
                    Button("Retirer", role: .destructive) {
                        if let c = retrait {
                            Task {
                                await agir(MesCoordonnees.retiree, recharger) {
                                    try await modele.cles.executer(MesCoordonnees.intention("retirer", c.id)) { (k: String) async throws -> Void in
                                        try await modele.client!.retirerCoordonnee(c.id, cle: k)
                                    }
                                }
                            }
                        }
                    }
                } message: {
                    if let c = retrait { Text("\(MesCoordonnees.libelleType(c.type_)) : \(c.valeur). L'établissement ne pourra plus vous joindre par ce moyen.") }
                }
            }
        }
        .navigationTitle("Mes coordonnées")
        .masqueSiCapture()
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: @escaping () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; geste = nil; retrait = nil }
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

private struct FeuilleCoordonnee: View {
    @Environment(\.dismiss) private var fermer
    let modele: AppModele
    let geste: Geste
    let envoi: Bool
    let valider: (String, @escaping () async throws -> Void) -> Void
    @State private var type = "email"
    @State private var valeur = ""
    @State private var libelle = ""
    @State private var usages: [String] = ["notifications"]
    @State private var correction = false

    var body: some View {
        NavigationStack {
            Form {
                switch geste {
                case .ajout:
                    Picker("Type", selection: $type) { ForEach(MesCoordonnees.types, id: \.code) { Text($0.libelle).tag($0.code) } }
                    TextField("Valeur", text: $valeur).textInputAutocapitalization(.never).autocorrectionDisabled()
                    TextField("Libellé (facultatif)", text: $libelle)
                    usagesChoix
                case .valeur(let c):
                    TextField("Nouvelle valeur", text: $valeur).textInputAutocapitalization(.never).autocorrectionDisabled()
                        .onAppear { if valeur.isEmpty { valeur = c.valeur } }
                    Toggle("Simple faute de frappe", isOn: $correction)
                case .usages(let c):
                    usagesChoix.onAppear { usages = MesCoordonnees.usagesModifiables(c) }
                }
            }
            .navigationTitle(titre)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Retour") { fermer() } }
                ToolbarItem(placement: .confirmationAction) { Button("Enregistrer") { enregistrer() }.disabled(envoi || !valide) }
            }
        }
    }

    private var titre: String {
        switch geste {
        case .ajout: return "Ajouter une coordonnée"
        case .valeur(let c): return "Modifier : \(MesCoordonnees.libelleType(c.type_))"
        case .usages(let c): return "Usages : \(MesCoordonnees.libelleType(c.type_))"
        }
    }

    private var valide: Bool {
        switch geste {
        case .ajout: return MesCoordonnees.saisie(type: type, valeur: valeur, libelle: libelle, usages: usages) != nil
        case .valeur(let c): return MesCoordonnees.valeur(valeur).map { $0 != c.valeur } ?? false
        case .usages: return true
        }
    }

    @ViewBuilder private var usagesChoix: some View {
        ForEach(MesCoordonnees.usages, id: \.code) { u in
            Toggle(u.libelle, isOn: Binding(get: { usages.contains(u.code) }, set: { _ in usages = MesCoordonnees.basculer(usages, u.code) }))
        }
    }

    private func enregistrer() {
        let client = modele
        switch geste {
        case .ajout:
            guard let s = MesCoordonnees.saisie(type: type, valeur: valeur, libelle: libelle, usages: usages) else { return }
            valider(MesCoordonnees.ajoutee) {
                _ = try await client.cles.executer(MesCoordonnees.intention("ajouter", "\(s.type_):\(s.valeur)")) { (k: String) async throws -> Coordonnee in
                    try await client.client!.ajouterCoordonnee(s, cle: k)
                }
            }
        case .valeur(let c):
            guard let v = MesCoordonnees.valeur(valeur) else { return }
            let corps = CoordonneeRemplacement(valeur: v, nature: correction ? "correction" : "remplacement")
            valider(MesCoordonnees.remplacee) {
                _ = try await client.cles.executer(MesCoordonnees.intention("remplacer", "\(c.id):\(v)")) { (k: String) async throws -> Coordonnee in
                    try await client.client!.remplacerCoordonnee(c.id, corps, cle: k)
                }
            }
        case .usages(let c):
            let corps = CoordonneeUsages(usages: usages, principal: c.principal)
            valider(MesCoordonnees.usagesEnregistres) {
                _ = try await client.cles.executer(MesCoordonnees.intention("usages", c.id), famille: "mes-coordonnees-usages:\(c.id)") { (k: String) async throws -> Coordonnee in
                    try await client.client!.usagesCoordonnee(c.id, corps, cle: k)
                }
            }
        }
    }
}
#endif
