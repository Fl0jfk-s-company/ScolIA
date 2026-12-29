#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 8 : envoyer un message à tous depuis le téléphone. Toujours un aperçu avant la confirmation.

let ecranMessageATous = EcranDeclare(.messageATous) { EcranMessageATous(modele: $0.modele) }

struct EcranMessageATous: View {
    let modele: AppModele
    @State private var titre = ""
    @State private var texte = ""
    @State private var parClasse = false
    @State private var classe: String?
    @State private var cible = "familles"
    @State private var push = true
    @State private var email = true
    @State private var sms = false
    @State private var sansDonnee = false
    @State private var apercu: DiffusionPreparee?
    @State private var erreur: String?
    @State private var version = 0
    @State private var envoi = false
    @State private var aConfirmer: DiffusionPreparee?
    @State private var suivi: [String: SuiviLecture] = [:]

    /// Toute retouche après l'aperçu l'efface : on ne confirme que ce qu'on a vu.
    private var saisie: [String] { [titre, texte, "\(parClasse)", classe ?? "", cible, "\(push)", "\(email)", "\(sms)", "\(sansDonnee)"] }

    var body: some View {
        List {
            Section("Message") {
                TextField("Titre", text: $titre).accessibilityIdentifier("diffusion-titre")
                TextField("Message", text: $texte, axis: .vertical).lineLimit(3...8).accessibilityIdentifier("diffusion-texte")
            }
            Section("À qui") {
                Picker("Audience", selection: $parClasse) {
                    Text("Tout l'établissement").tag(false)
                    Text("Les familles d'une classe").tag(true)
                }
                if parClasse {
                    Chargeur(modele: modele, cle: "diffusion-classes", charger: {
                        Lecture(valeur: try await modele.client!.classesPourDiffusion(String(ISO8601DateFormatter().string(from: Date()).prefix(10))), horsLigne: false, horodatage: Date())
                    }) { liste, _ in
                        Picker("Classe", selection: $classe) {
                            Text("Choisir").tag(String?.none)
                            ForEach(liste) { c in Text(c.libelle).tag(String?.some(c.id)) }
                        }
                    }
                } else {
                    Picker("Destinataires", selection: $cible) {
                        ForEach(MessageATous.cibles, id: \.0) { code, libelle in Text(libelle).tag(code) }
                    }
                }
            }
            Section("En plus de l'ENT") {
                Toggle("Notification mobile", isOn: $push)
                Toggle("E-mail", isOn: $email)
                Toggle("SMS", isOn: $sms)
                Toggle("Aucune donnée sensible : envoyer le texte en entier", isOn: $sansDonnee)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Voir l'aperçu") { Task { await preparer() } }.disabled(envoi).accessibilityIdentifier("diffusion-apercu")
            }
            if let a = apercu {
                Section("Aperçu") {
                    Text("\(MessageATous.personnes(a.nbPersonnes)), \(a.nbExclus) exclue(s), \(a.nbNonJoignables) sans moyen de contact.")
                    Text("Hors de l'ENT, on lira : « \(a.texteExterne) »")
                    if a.remiseSimulee { Text("Aucun SMS, e-mail ni notification ne part encore : le message se lira dans l'ENT.") }
                    if a.quatreYeux { Text("Une deuxième personne devra valider.") }
                    ForEach(a.bloquants + a.avertissements, id: \.self) { Text(MessageATous.libelleBlocage($0)).foregroundStyle(.red) }
                    Button("Confirmer l'envoi") { aConfirmer = a }.disabled(envoi || !a.bloquants.isEmpty)
                }
            }
            Section("Messages préparés") {
                Chargeur(modele: modele, cle: "diffusions#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.diffusionsPreparees(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun message.") }
                    ForEach(liste) { d in ligne(d) }
                }
            }
        }
        .navigationTitle("Message à tous")
        .masqueSiCapture()
        .onChange(of: saisie) { _, _ in apercu = nil }
        .confirmationDialog("Envoyer ce message ?", isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
                            titleVisibility: .visible, presenting: aConfirmer) { d in
            Button("Envoyer") { Task { await confirmer(d) } }
            Button("Annuler", role: .cancel) {}
        } message: { d in Text("\(d.titre) : \(MessageATous.personnes(d.nbPersonnes)).\n\n\(d.texte)") }
    }

    @ViewBuilder
    private func ligne(_ d: DiffusionPreparee) -> some View {
        VStack(alignment: .leading) {
            Text(d.titre).font(.subheadline.bold())
            Text("\(MessageATous.libelleStatut(d.statut)) · \(MessageATous.personnes(d.nbPersonnes))")
            if MessageATous.aRelire(d.statut) { Text(d.texte) }
            if let s = suivi[d.id] {
                Text("\(s.transmis) envoyé(s), \(s.lus) lu(s), \(s.nonLus) non lu(s), \(s.nonJoignables) sans moyen de contact.")
                if s.relancable { Button("Relancer les non-lecteurs") { Task { await geste(d.id, "relancer") } }.buttonStyle(.borderless) }
            }
            if d.statut == "apercu" { Button("Confirmer") { aConfirmer = d }.buttonStyle(.borderless) }
            ForEach(MessageATous.gestes(d.statut, peutValider: d.peutValider ?? false), id: \.0) { code, libelle in
                Button(libelle) { if code == "valider" { aConfirmer = d } else { Task { await geste(d.id, code) } } }.buttonStyle(.borderless)
            }
            if MessageATous.termine(d.statut) { Button("Qui a lu ?") { Task { await suivre(d.id) } }.buttonStyle(.borderless) }
        }
    }

    @MainActor
    private func preparer() async {
        erreur = MessageATous.erreur(titre: titre, texte: texte, classeChoisie: classe != nil, parClasse: parClasse)
        guard erreur == nil else { return }
        let nettoyer: (String) -> String = { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        let corps = DemandeDiffusion(titre: nettoyer(titre), texte: nettoyer(texte), audienceType: parClasse ? "classe" : "etablissement",
                                     audienceRef: parClasse ? classe : nil, cible: parClasse ? "familles" : cible,
                                     canalPush: push, canalEmail: email, canalSms: sms, texteC0: sansDonnee)
        envoi = true
        defer { envoi = false }
        erreur = await executerGeste(modele, coupure: MessageATous.messageCoupure) { apercu = try await modele.client!.apercuDiffusion(corps) }
        version += 1
    }

    @MainActor
    private func confirmer(_ d: DiffusionPreparee) async {
        erreur = await executerGeste(modele, coupure: MessageATous.messageCoupure) {
            if d.statut == "en_attente_validation" {
                try await modele.cles.executer("diffusion-valider:\(d.id)") { (k: String) in try await modele.client!.gesteDiffusion(d.id, "valider", cle: k) }
                return
            }
            _ = try await modele.cles.executer("diffusion-confirmer:\(d.id)") { (k: String) in
                try await modele.client!.confirmerDiffusion(d.id, empreinte: d.empreinte, cle: k)
            }
            if apercu?.id == d.id { titre = ""; texte = ""; apercu = nil }
        }
        version += 1
    }

    @MainActor
    private func geste(_ id: String, _ code: String) async {
        erreur = await executerGeste(modele, coupure: MessageATous.messageCoupure) { try await modele.client!.gesteDiffusion(id, code) }
        suivi[id] = nil
        version += 1
    }

    @MainActor
    private func suivre(_ id: String) async {
        erreur = await executerGeste(modele, coupure: MessageATous.messageCoupure) { suivi[id] = try await modele.client!.suiviDiffusion(id) }
    }
}
#endif
