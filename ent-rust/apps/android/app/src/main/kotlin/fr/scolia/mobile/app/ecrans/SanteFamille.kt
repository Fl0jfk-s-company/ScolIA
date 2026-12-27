package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccordMajeurBody
import fr.scolia.mobile.core.AppelFamilleBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FamilleRemise
import fr.scolia.mobile.core.FamilleSante
import fr.scolia.mobile.core.JoignableSante
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MouvementInfirmerie
import fr.scolia.mobile.core.PresentationBody
import fr.scolia.mobile.core.QuiAppeler
import fr.scolia.mobile.core.demanderRappelFamille
import fr.scolia.mobile.core.familleSante
import fr.scolia.mobile.core.informerFamille
import fr.scolia.mobile.core.noterAppelFamille
import fr.scolia.mobile.core.refuserPresentation
import fr.scolia.mobile.core.remettreEleveSante
import kotlinx.coroutines.launch

/** Une écriture à confirmer avant envoi. */
private class AConfirmer(val titre: String, val texte: String, val action: () -> Unit)

/**
 * « Famille et remise » d'un élève présent à l'infirmerie (socle 34, S2b) : appeler d'un geste, noter l'appel, demander un
 * rappel, informer, remettre ou refuser. Lue à chaque ouverture (tracée), rien n'est gardé sur l'appareil.
 */
@Composable
fun FicheFamilleSante(modele: AppModele, m: MouvementInfirmerie, retour: () -> Unit) {
    val client = modele.client!!
    BackHandler(onBack = retour)
    TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp).testTag("famille-retour")) { Text("Retour à l'infirmerie") }
    Titre("Famille et remise : ${m.eleveNom}")
    Chargeur(m.id, modele::sessionPerdue, { Lecture(client.familleSante(m.id), false, System.currentTimeMillis()) }) { f, recharger ->
        ContenuFamille(modele, f, recharger, retour)
    }
}

@Composable
private fun ContenuFamille(modele: AppModele, f: FamilleSante, recharger: () -> Unit, retour: () -> Unit) {
    val client = modele.client!!
    val liens = LocalUriHandler.current
    val portee = rememberCoroutineScope()
    var occupe by remember { mutableStateOf(false) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var accord by remember(f.mouvementId) { mutableStateOf(false) }
    var mode by remember(f.mouvementId) { mutableStateOf<String?>(null) }
    var personne by remember(f.mouvementId) { mutableStateOf<String?>(null) }
    var piece by remember(f.mouvementId) { mutableStateOf(false) }
    var aConfirmer by remember { mutableStateOf<AConfirmer?>(null) }

    fun agir(succes: () -> Unit = recharger, travail: suspend () -> Unit) {
        occupe = true
        info = null
        erreur = null
        portee.launch {
            try {
                travail()
                succes()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti. Réessayez."
            } finally {
                occupe = false
            }
        }
    }

    fun noter(j: JoignableSante, resultat: String) = agir {
        val corps = AppelFamilleBody(j.personneId, resultat, f.majeur && accord)
        modele.cles.executer(FamilleRemise.intentionAppel(f.mouvementId, corps)) { k -> client.noterAppelFamille(f.mouvementId, corps, k) }
    }

    fun refuser(qui: String, corps: PresentationBody) {
        aConfirmer = AConfirmer("Refuser la remise ?", "$qui : la présentation est tracée et la direction doit être appelée.") {
            agir {
                val r = modele.cles.executer(FamilleRemise.intentionRefus(f.mouvementId, corps)) { k -> client.refuserPresentation(f.mouvementId, corps, k) }
                info = r.consigne
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        f.consigne?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.titleMedium) }
        info?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("famille-info")) }
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("famille-erreur")) }
        if (f.interdites.isNotEmpty()) {
            Titre("Ne pas remettre à")
            f.interdites.forEach { i ->
                Text(i.nom, color = MaterialTheme.colorScheme.error)
                if (f.remise == null) {
                    OutlinedButton(
                        enabled = !occupe,
                        onClick = { refuser(i.nom, PresentationBody(i.personneId, "interdite")) },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    ) { Text("Se présente : refuser") }
                }
            }
        }
        if (f.majeur) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(accord, { accord = it }, modifier = Modifier.testTag("accord-majeur"))
                Text("Élève majeur : il accepte que sa famille soit contactée ou vienne le chercher.")
            }
        }

        Titre("Joignables")
        if (f.joignables.isEmpty()) Text("Aucune personne à contacter.")
        f.joignables.forEach { j ->
            Ligne(j.nom, listOfNotNull(j.relation.ifBlank { null }, if (j.titulaire) "responsable légal" else null).joinToString(" · ").ifBlank { null }, if (j.peutRecuperer) "peut récupérer" else "ne peut pas récupérer")
            if (FamilleRemise.contactPermis(f, accord)) {
                FamilleRemise.numeros(j).forEach { n ->
                    // Sans téléphonie (tablette), le numéro reste lisible.
                    OutlinedButton(
                        onClick = { runCatching { liens.openUri(QuiAppeler.lienTel(n)) } },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appeler-${j.personneId}"),
                    ) { Text("Appeler $n") }
                }
                if (f.remise == null) {
                    Text("Noter l'appel :", style = MaterialTheme.typography.bodySmall)
                    FamilleRemise.RESULTATS.chunked(2).forEach { paire ->
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            paire.forEach { r ->
                                OutlinedButton(enabled = !occupe, onClick = { noter(j, r) }, modifier = Modifier.heightIn(min = 48.dp).testTag("noter-$r-${j.personneId}")) {
                                    Text(FamilleRemise.libelleResultat(r))
                                }
                            }
                        }
                    }
                }
            }
            if (f.remise == null) {
                TextButton(enabled = !occupe, onClick = { refuser(j.nom, FamilleRemise.presentation(j)) }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(if (j.peutRecuperer) "Se présente sans pièce d'identité" else "Se présente : refuser")
                }
            }
            HorizontalDivider()
        }
        if (f.remise == null) {
            OutlinedButton(
                enabled = !occupe,
                onClick = { refuser("Personne inconnue", PresentationBody(null, "inconnue")) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Une personne inconnue se présente") }
        }

        if (f.appels.isNotEmpty()) {
            Titre("Appels")
            f.appels.forEach { a ->
                Ligne(f.joignables.firstOrNull { it.personneId == a.personneId }?.nom ?: "Famille", FamilleRemise.libelleResultat(a.resultat), a.appeleLe.drop(11).take(5))
            }
        }
        if (FamilleRemise.avisPermis(f)) {
            OutlinedButton(
                enabled = !occupe && !f.rappelDemande && f.remise == null,
                onClick = {
                    aConfirmer = AConfirmer("Demander un rappel ?", "Les responsables reçoivent « merci de rappeler l'infirmerie ».") {
                        agir {
                            modele.cles.executer(FamilleRemise.intentionRappel(f.mouvementId)) { k -> client.demanderRappelFamille(f.mouvementId, AccordMajeurBody(), k) }
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("famille-rappel"),
            ) { Text(if (f.rappelDemande) "Rappel déjà demandé" else "Demander de rappeler") }
            OutlinedButton(
                enabled = !occupe,
                onClick = {
                    aConfirmer = AConfirmer("Informer la famille ?", "Un avis neutre du passage est envoyé, sans motif.") {
                        agir {
                            val r = modele.cles.executer(FamilleRemise.intentionInformation(f.mouvementId)) { k -> client.informerFamille(f.mouvementId, AccordMajeurBody(), k) }
                            info = if (r.nouvelle) "Famille informée." else "La famille avait déjà été informée."
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("famille-informer"),
            ) { Text("Informer du passage") }
        }

        Titre("Remise")
        val faite = f.remise
        if (faite != null) {
            Text("${FamilleRemise.libelleMode(faite.mode)} à ${faite.remisLe.drop(11).take(5)} (UTC).")
        } else {
            val modes = FamilleRemise.modes(f)
            if (modes.isEmpty()) Text("Aucune remise possible : appelez la direction.")
            modes.forEach { x ->
                FilterChip(selected = mode == x, onClick = { mode = x }, label = { Text(FamilleRemise.libelleMode(x)) }, modifier = Modifier.testTag("mode-$x"))
            }
            val choisi = mode
            if (choisi != null && FamilleRemise.accompagne(choisi)) {
                FamilleRemise.remisables(f).forEach { j ->
                    FilterChip(selected = personne == j.personneId, onClick = { personne = j.personneId; piece = false }, label = { Text(j.nom) }, modifier = Modifier.testTag("remis-${j.personneId}"))
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(piece, { piece = it }, modifier = Modifier.testTag("piece-controlee"))
                    Text("Pièce d'identité contrôlée")
                }
            }
            val manque = choisi?.let { FamilleRemise.erreurRemise(f, it, personne, piece, accord) }
            manque?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            Button(
                enabled = !occupe && choisi != null && manque == null,
                onClick = {
                    val x = choisi ?: return@Button
                    val corps = FamilleRemise.corpsRemise(x, personne, piece, f.majeur && accord)
                    val qui = f.joignables.firstOrNull { it.personneId == corps.personneId }?.nom
                    aConfirmer = AConfirmer("Confirmer la remise ?", listOfNotNull(FamilleRemise.libelleMode(x), qui).joinToString(" : ")) {
                        agir(succes = retour) {
                            modele.cles.executer(FamilleRemise.intentionRemise(f.mouvementId, corps)) { k -> client.remettreEleveSante(f.mouvementId, corps, k) }
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remettre"),
            ) { Text("Remettre l'élève") }
        }
    }

    val c = aConfirmer
    if (c != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aConfirmer = null },
            title = { Text(c.titre) },
            text = { Text(c.texte) },
            confirmButton = { TextButton(onClick = { aConfirmer = null; c.action() }, modifier = Modifier.testTag("famille-confirmer")) { Text("Confirmer") } },
            dismissButton = { TextButton(onClick = { aConfirmer = null }) { Text("Annuler") } },
        )
    }
}
