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
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    if let m = message { Text(m) }
                    if lues.adressesMasquees { Text("Les adresses postales ne sont pas affichées pour ce compte.").font(Academie.police(.footnote)) }
                    let v = MesCoordonnees.enVigueur(lues.coordonnees)
                    if v.isEmpty { Text(MesCoordonnees.aucune) }
                    ForEach(v) { c in
                        VStack(alignment: .leading, spacing: 4) {
                            Ligne(titre: MesCoordonnees.libelleType(c.type_) + (c.libelle.flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""),
                                  detail: MesCoordonnees.libelleVerification(c), droite: c.valeur)
                            if !c.usages.isEmpty { Text(c.usages.map(MesCoordonnees.libelleUsage).joined(separator: " · ")).font(Academie.police(.caption)) }
                            // Trois boutons sur une même ligne de liste : sans ce style, un toucher les déclencherait tous.
                            Button("Modifier la valeur") { ouvrir(.valeur(c)) }.buttonStyle(.borderless).disabled(envoi)
                            Button("Choisir les usages") { ouvrir(.usages(c)) }.buttonStyle(.borderless).disabled(envoi)
                            Button("Retirer", role: .destructive) { retrait = c }.buttonStyle(.borderless).disabled(envoi)
                        }
                    }
                    Button("Ajouter une coordonnée") { ouvrir(.ajout) }.disabled(envoi)
                }

                Section { Text(MesCoordonnees.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                .sheet(item: $geste) { g in
                    FeuilleCoordonnee(modele: modele, geste: g, envoi: envoi, erreur: erreur) { ok, action in Task { await agir(ok, recharger, action) } }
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
            LangueDesMessages(modele: modele)
        }
        .navigationTitle("Mes coordonnées")
        .masqueSiCapture()
    }

    private func ouvrir(_ g: Geste) {
        erreur = nil
        message = nil
        geste = g
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: @escaping () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        // Après un échec, la feuille reste ouverte avec la saisie : rien n'est à réécrire.
        defer { envoi = false; retrait = nil }
        do {
            try await action()
            message = succes
            geste = nil
            recharger()
        } catch ErreurApi.nonAuthentifie {
            geste = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            geste = nil
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Langue des messages (I-015). Sans préférences lisibles, rien n'est affiché.
private struct LangueDesMessages: View {
    let modele: AppModele
    @State private var preferences: [String: JSONValue]?
    @State private var choix = "fr"
    @State private var envoi = false
    @State private var retour: String?

    var body: some View {
        Group {
            if let p = preferences {
                Section("Langue des messages") {
                    Text("Les messages de l'établissement peuvent vous être traduits. Le message d'origine reste visible et fait foi.").font(Academie.police(.footnote))
                    Picker("Langue", selection: $choix) { ForEach(Traductions.langues, id: \.code) { Text($0.nom).tag($0.code) } }
                    if let r = retour { Text(r) }
                    Button("Enregistrer la langue") { enregistrer(p) }.disabled(envoi)
                }
            } else {
                // Une vue vide ne lancerait pas la tâche de lecture.
                Color.clear.frame(height: 0).listRowBackground(Color.clear)
            }
        }
        .task {
            if let p = try? await modele.client!.mesPreferencesContact() {
                preferences = p
                choix = Traductions.langueDe(p)
            }
        }
    }

    private func enregistrer(_ p: [String: JSONValue]) {
        envoi = true
        retour = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                preferences = try await modele.client!.definirMesPreferencesContact(Traductions.avecLangue(p, choix))
                retour = "Langue enregistrée."
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                retour = error.localizedDescription
            }
        }
    }
}

private struct FeuilleCoordonnee: View {
    @Environment(\.dismiss) private var fermer
    let modele: AppModele
    let geste: Geste
    let envoi: Bool
    let erreur: String?
    let valider: (String, @escaping () async throws -> Void) -> Void
    @State private var type = "email"
    @State private var valeur = ""
    @State private var libelle = ""
    @State private var usages: [String] = ["notifications"]
    @State private var correction = false

    var body: some View {
        NavigationStack {
            Form {
                if let e = erreur { MessageErreur(texte: e) }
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
            .interactiveDismissDisabled(envoi)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Retour") { fermer() }.disabled(envoi) }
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
                _ = try await client.cles.executer(MesCoordonnees.intentionAjouter(s)) { (k: String) async throws -> Coordonnee in
                    try await client.client!.ajouterCoordonnee(s, cle: k)
                }
            }
        case .valeur(let c):
            guard let v = MesCoordonnees.valeur(valeur) else { return }
            let corps = CoordonneeRemplacement(valeur: v, nature: correction ? "correction" : "remplacement")
            valider(MesCoordonnees.remplacee) {
                _ = try await client.cles.executer(MesCoordonnees.intentionRemplacer(c.id, corps), famille: MesCoordonnees.familleRemplacer(c.id)) { (k: String) async throws -> Coordonnee in
                    try await client.client!.remplacerCoordonnee(c.id, corps, cle: k)
                }
            }
        case .usages(let c):
            let corps = CoordonneeUsages(usages: usages, principal: c.principal)
            valider(MesCoordonnees.usagesEnregistres) {
                _ = try await client.cles.executer(MesCoordonnees.intentionUsages(c.id, corps), famille: MesCoordonnees.familleUsages(c.id)) { (k: String) async throws -> Coordonnee in
                    try await client.client!.usagesCoordonnee(c.id, corps, cle: k)
                }
            }
        }
    }
}
#endif
