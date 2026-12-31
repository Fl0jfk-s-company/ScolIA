package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DemandeAchat
import fr.scolia.mobile.core.DemandesAchat
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ajouterLigneAchat
import fr.scolia.mobile.core.annulerDemandeAchat
import fr.scolia.mobile.core.categoriesAchat
import fr.scolia.mobile.core.creerDemandeAchat
import fr.scolia.mobile.core.demandeAchat
import fr.scolia.mobile.core.demandesAchat
import fr.scolia.mobile.core.refuserDemandeAchat
import fr.scolia.mobile.core.renvoyerDemandeAchat
import fr.scolia.mobile.core.soumettreDemandeAchat
import fr.scolia.mobile.core.validerDemandeAchat
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Demandes d'achat » (une ligne dans [RegistreEcrans]). */
val ecranDemandesAchat = EcranDeclare(DemandesAchat.MODULE) { m, _, _ -> EcranDemandesAchat(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Un geste en attente de confirmation : son code serveur, la question posée, et si un motif est exigé. */
private class GesteAchat(val code: String, val libelle: String, val question: String, val motifObligatoire: Boolean)

private enum class VueAchat { MES, A_VALIDER, NOUVELLE }

/**
 * Comptabilité, demandes d'achat (socle 48, CG3) : créer une demande courte et la soumettre, suivre ses états ; pour un
 * responsable, la liste « À valider » avec les contrôles (disponible, doublon, devis) et valider, refuser ou renvoyer.
 * Rien n'est mis en cache hors ligne ; chaque geste passe par une confirmation, et le serveur juge les droits.
 */
@Composable
fun EcranDemandesAchat(modele: AppModele) {
    var vue by remember { mutableStateOf(VueAchat.MES) }
    var choisie by remember { mutableStateOf<DemandeAchat?>(null) }
    var version by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demandes d'achat")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("achat-info")) { Text(it, Modifier.padding(16.dp)) } }
        val d = choisie
        if (d != null) {
            DetailAchat(modele, d, vue == VueAchat.A_VALIDER, onRetour = { choisie = null; version++ }, onInfo = { info = it })
            return@Column
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ vue = VueAchat.MES; info = null }, Modifier.heightIn(min = 48.dp).testTag("achat-onglet-mes")) { Text("Mes demandes") }
            OutlinedButton({ vue = VueAchat.A_VALIDER; info = null }, Modifier.heightIn(min = 48.dp).testTag("achat-onglet-valider")) { Text("À valider") }
            Button({ vue = VueAchat.NOUVELLE; info = null }, Modifier.heightIn(min = 48.dp).testTag("achat-onglet-nouvelle")) { Text("Nouvelle") }
        }
        when (vue) {
            VueAchat.NOUVELLE -> NouvelleDemande(modele, onCreee = { info = "Demande ${it.numero} enregistrée en brouillon."; version++; vue = VueAchat.MES; choisie = it })
            VueAchat.MES, VueAchat.A_VALIDER -> {
                val portee = if (vue == VueAchat.MES) "mes" else "a_valider"
                val client = modele.client!!
                Chargeur("achats#$portee#$version", modele::sessionPerdue, { directe(DemandesAchat.ordonner(client.demandesAchat(portee))) }) { l, recharger ->
                    if (l.isEmpty()) Text(if (vue == VueAchat.MES) "Aucune demande." else "Aucune demande à valider.", style = MaterialTheme.typography.bodyMedium)
                    l.forEach { x ->
                        Column(Modifier.clickable(role = Role.Button) { info = null; choisie = x }.testTag("achat-${x.id}")) {
                            Ligne(DemandesAchat.titre(x), DemandesAchat.detail(x))
                        }
                        HorizontalDivider()
                    }
                    TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
                }
            }
        }
    }
}

@Composable
private fun NouvelleDemande(modele: AppModele, onCreee: (DemandeAchat) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var objet by remember { mutableStateOf("") }
    var designation by remember { mutableStateOf("") }
    var quantite by remember { mutableStateOf("1") }
    var prix by remember { mutableStateOf("") }
    var fournisseur by remember { mutableStateOf("") }
    var lieu by remember { mutableStateOf("") }
    var justification by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var categorie by remember { mutableStateOf<String?>(null) }
    val corps = DemandesAchat.corps(objet, designation, quantite, prix, fournisseur, lieu, justification, categorie)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("achat-nouvelle")) {
        OutlinedTextField(objet, { objet = it.take(DemandesAchat.MAX_OBJET) }, label = { Text("Objet de la demande") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(designation, { designation = it.take(DemandesAchat.MAX_OBJET) }, label = { Text("Article") }, modifier = Modifier.fillMaxWidth())
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(quantite, { quantite = it.filter(Char::isDigit).take(4) }, label = { Text("Quantité") }, modifier = Modifier.weight(1f))
            OutlinedTextField(prix, { prix = it.take(12) }, label = { Text("Prix HT unitaire (€)") }, modifier = Modifier.weight(1f))
        }
        Chargeur("achats-categories", modele::sessionPerdue, { directe(DemandesAchat.categoriesChoisissables(client.categoriesAchat())) }) { cats, _ ->
            Text("Catégorie d'achat", style = MaterialTheme.typography.titleSmall)
            if (cats.isEmpty()) Text("Aucune catégorie d'achat n'est configurée : demandez à la comptabilité.", style = MaterialTheme.typography.bodySmall)
            cats.forEach { c ->
                Column(Modifier.fillMaxWidth().clickable(role = Role.Button) { categorie = c.code }.testTag("achat-categorie-${c.code}")) {
                    Ligne((if (categorie == c.code) "● " else "○ ") + c.libelle, c.code)
                }
            }
        }
        OutlinedTextField(fournisseur, { fournisseur = it.take(DemandesAchat.MAX_FOURNISSEUR) }, label = { Text("Fournisseur suggéré (facultatif)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(lieu, { lieu = it.take(DemandesAchat.MAX_LIEU) }, label = { Text("Lieu de livraison (facultatif)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(justification, { justification = it.take(DemandesAchat.MAX_JUSTIFICATION) }, label = { Text("Justification (facultatif)") }, minLines = 2, modifier = Modifier.fillMaxWidth())
        Text("Une demande plus détaillée (plusieurs articles, devis, pièces) se complète sur le web.", style = MaterialTheme.typography.bodySmall)
        MessageErreur(erreur)
        Button(onClick = { erreur = null; confirmer = true }, enabled = corps != null && !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-creer")) { Text("Créer la demande") }
    }
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Enregistrer cette demande en brouillon ?") },
            text = { Text("${corps.objet} · ${corps.lignes.first().quantite} × ${DemandesAchat.euros(corps.lignes.first().puHtCentimes)} HT. Vous la soumettrez ensuite à validation.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("achat-creer-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        try {
                            val d = modele.cles.executer(DemandesAchat.intentionCreer(corps)) { k -> client.creerDemandeAchat(corps, k) }
                            onCreee(d.demande)
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: ErreurApi.HorsLigne) {
                            erreur = DemandesAchat.MESSAGE_COUPURE
                        } catch (x: Exception) {
                            erreur = x.message
                        } finally {
                            envoi = false
                            confirmer = false
                        }
                    }
                }) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/** Ajouter un article à un brouillon, le sien ou la demande partagée d'un collègue : le serveur juge qui le peut. */
@Composable
private fun AjouterArticle(modele: AppModele, demande: String, onAjoute: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var ouvert by remember { mutableStateOf(false) }
    var designation by remember { mutableStateOf("") }
    var quantite by remember { mutableStateOf("1") }
    var prix by remember { mutableStateOf("") }
    var categorie by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    if (!ouvert) {
        OutlinedButton(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-ligne-ouvrir")) { Text("Ajouter un article") }
        return
    }
    val corps = DemandesAchat.ligne(designation, quantite, prix, categorie)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        OutlinedTextField(designation, { designation = it.take(DemandesAchat.MAX_OBJET) }, label = { Text("Article") }, modifier = Modifier.fillMaxWidth())
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(quantite, { quantite = it.filter(Char::isDigit).take(4) }, label = { Text("Quantité") }, modifier = Modifier.weight(1f))
            OutlinedTextField(prix, { prix = it.take(12) }, label = { Text("Prix HT unitaire (€)") }, modifier = Modifier.weight(1f))
        }
        Chargeur("achats-categories-ligne", modele::sessionPerdue, { directe(DemandesAchat.categoriesChoisissables(client.categoriesAchat())) }) { cats, _ ->
            cats.forEach { c ->
                Column(Modifier.fillMaxWidth().clickable(role = androidx.compose.ui.semantics.Role.Button) { categorie = c.code }) {
                    Ligne((if (categorie == c.code) "● " else "○ ") + c.libelle, c.code)
                }
            }
        }
        MessageErreur(erreur)
        Button(
            enabled = corps != null && !envoi,
            modifier = Modifier.heightIn(min = 48.dp).testTag("achat-ligne-ajouter"),
            onClick = {
                val b = corps ?: return@Button
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        modele.cles.executer(DemandesAchat.intention("ligne", demande, "${b.ligne.designation}/${b.ligne.quantite}/${b.ligne.puHtCentimes}")) { k ->
                            client.ajouterLigneAchat(demande, b, k)
                        }
                        ouvert = false
                        onAjoute()
                    } catch (x: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (x: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(x.message)
                    } catch (x: kotlinx.coroutines.CancellationException) {
                        throw x
                    } catch (x: ErreurApi.HorsLigne) {
                        erreur = DemandesAchat.MESSAGE_COUPURE
                    } catch (x: Exception) {
                        erreur = x.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Ajouter") }
    }
}

@Composable
private fun DetailAchat(modele: AppModele, d: DemandeAchat, aValider: Boolean, onRetour: () -> Unit, onInfo: (String) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var geste by remember { mutableStateOf<GesteAchat?>(null) }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    TextButton(onClick = onRetour, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-retour")) { Text("‹ Retour à la liste") }
    MessageErreur(erreur)
    Chargeur("achat-detail#${d.id}#$version", modele::sessionPerdue, { directe(client.demandeAchat(d.id)) }) { det, recharger ->
        val x = det.demande
        Ligne(DemandesAchat.titre(x), DemandesAchat.detail(x))
        x.motifDecision?.let { Text("Motif : $it", style = MaterialTheme.typography.bodyMedium) }
        listOfNotNull(x.fournisseurSuggere?.let { "Fournisseur suggéré : $it" }, x.lieuLivraison?.let { "Livraison : $it" }, x.justification?.let { "Justification : $it" })
            .forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
        Titre("Lignes")
        det.lignes.forEach { l -> Ligne(l.designation, "${l.quantite} × ${DemandesAchat.euros(l.puHtCentimes)} HT", DemandesAchat.euros(l.totalHtCentimes)) }
        if (!aValider && DemandesAchat.soumettable(x)) {
            AjouterArticle(modele, x.id, onAjoute = { version++ })
        }
        val alertes = DemandesAchat.alertes(det.controles)
        if (alertes.isNotEmpty()) {
            Titre("Contrôles")
            alertes.forEach { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        }
        det.controles.disponibles.filter { it.budgete }.forEach { Ligne("Compte ${it.compteNumero}", it.compteLibelle, DemandesAchat.euros(it.disponibleApresCentimes)) }
        if (det.validations.isNotEmpty()) {
            Titre("Historique")
            det.validations.forEach { v -> Ligne(DemandesAchat.libelleEtape(v.etape).ifEmpty { v.etape } + " · " + v.decision, v.motif) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (!aValider && DemandesAchat.soumettable(x)) {
                Button(onClick = { motif = ""; geste = GesteAchat("soumettre", "Soumettre", DemandesAchat.questionSoumettre(x), false) }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-soumettre")) { Text("Soumettre") }
            }
            if (aValider && DemandesAchat.decidable(x)) {
                Button(onClick = { motif = ""; geste = GesteAchat("valider", "Valider", DemandesAchat.questionValider(x), DemandesAchat.motifObligatoireValider(x, det.controles)) }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-valider")) { Text("Valider") }
                OutlinedButton(onClick = { motif = ""; geste = GesteAchat("renvoyer", "Renvoyer", DemandesAchat.questionRenvoyer(x), true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-renvoyer")) { Text("Renvoyer") }
                OutlinedButton(onClick = { motif = ""; geste = GesteAchat("refuser", "Refuser", DemandesAchat.questionRefuser(x), true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-refuser")) { Text("Refuser") }
            }
        }
        if (!aValider && DemandesAchat.annulable(x)) {
            OutlinedButton(onClick = { motif = ""; geste = GesteAchat("annuler", "Annuler la demande", DemandesAchat.questionAnnuler(x), true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("achat-annuler")) { Text("Annuler la demande") }
        }
        TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
    }
    geste?.let { g ->
        val motifOk = !g.motifObligatoire || DemandesAchat.motifRecevable(motif)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) geste = null },
            title = { Text(g.question) },
            text = {
                if (g.motifObligatoire || g.code == "valider") {
                    Column {
                        OutlinedTextField(
                            motif,
                            { motif = it.take(DemandesAchat.MAX_MOTIF) },
                            label = { Text(if (g.motifObligatoire) "Motif (obligatoire)" else "Motif (facultatif)") },
                            minLines = 2,
                            modifier = Modifier.fillMaxWidth().testTag("achat-motif"),
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(enabled = !envoi && motifOk, modifier = Modifier.testTag("achat-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            val k = DemandesAchat.intention(g.code, d.id, motif)
                            modele.cles.executer(k) { cle ->
                                when (g.code) {
                                    "soumettre" -> client.soumettreDemandeAchat(d.id, cle)
                                    "valider" -> client.validerDemandeAchat(d.id, motif, cle)
                                    "refuser" -> client.refuserDemandeAchat(d.id, motif, cle)
                                    "renvoyer" -> client.renvoyerDemandeAchat(d.id, motif, cle)
                                    else -> client.annulerDemandeAchat(d.id, motif, cle)
                                }
                            }
                            onInfo("Demande ${d.numero} : ${g.libelle.lowercase()} enregistré.")
                            version++
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: ErreurApi.HorsLigne) {
                            erreur = DemandesAchat.MESSAGE_COUPURE
                            version++
                        } catch (x: ErreurApi.Interdit) {
                            erreur = x.message ?: DemandesAchat.SANS_DROIT
                            version++
                        } catch (x: Exception) {
                            erreur = x.message
                            version++
                        } finally {
                            envoi = false
                            geste = null
                        }
                    }
                }) { Text(g.libelle) }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Annuler") } },
        )
    }
}
