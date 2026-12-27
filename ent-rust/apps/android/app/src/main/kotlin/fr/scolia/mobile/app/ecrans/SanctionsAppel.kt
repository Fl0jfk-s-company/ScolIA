package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExclusionRepli
import fr.scolia.mobile.core.SanctionsAppel
import fr.scolia.mobile.core.TypePunition
import fr.scolia.mobile.core.declarerIncident
import fr.scolia.mobile.core.donnerPunition
import fr.scolia.mobile.core.exclureDuCours
import fr.scolia.mobile.core.typesPunition
import kotlinx.coroutines.launch

private enum class GesteSanction { EXCLURE, PUNIR, INCIDENT }

/**
 * Exclusion de cours, punition et incident depuis une ligne d'appel (discipline, socle 13, lot D11). Le professeur choisit un
 * geste, remplit le strict nécessaire, confirme. Le serveur juge (droit sur l'élève, contenu du motif écrit pour la famille,
 * une exclusion par appel et par élève) et son refus s'affiche tel quel. Rien n'est gardé hors ligne ni en brouillon.
 */
@Composable
fun BoutonSanctions(modele: AppModele, appelId: String, eleveId: String, nom: String, punit: Boolean, incident: Boolean) {
    var ouvert by remember { mutableStateOf(false) }
    var geste by remember { mutableStateOf<GesteSanction?>(null) }
    var motif by remember { mutableStateOf("") }
    var travail by remember { mutableStateOf("") }
    var accompagne by remember { mutableStateOf("seul") }
    var type by remember { mutableStateOf<TypePunition?>(null) }
    var types by remember { mutableStateOf<List<TypePunition>>(emptyList()) }
    var gravite by remember { mutableStateOf("ordinaire") }
    var role by remember { mutableStateOf("auteur_presume") }
    var faits by remember { mutableStateOf("") }
    // L'heure du fait est figée à l'ouverture du formulaire : un nouvel essai renvoie la même requête (même clé d'idempotence).
    var instant by remember { mutableStateOf(java.time.Instant.now()) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var fait by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    TextButton(onClick = { ouvert = true; fait = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("sanctions-$eleveId")) { Text("Sanction ou incident") }
    if (!ouvert) return

    fun fermer() { ouvert = false; geste = null; motif = ""; travail = ""; accompagne = "seul"; type = null; gravite = "ordinaire"; role = "auteur_presume"; faits = ""; erreur = null; fait = null }

    // Types de punition : liste du règlement ; un refus ou une coupure laisse la liste vide (le serveur dira pourquoi).
    LaunchedEffect(geste) {
        if (geste == GesteSanction.PUNIR && types.isEmpty()) {
            types = try { SanctionsAppel.types(modele.client!!.typesPunition()) } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { emptyList() }
        }
    }

    val exclusion = SanctionsAppel.exclusion(eleveId, motif, travail, accompagne)
    val punition = SanctionsAppel.punition(type?.id, eleveId, motif, travail, type?.dureeDefautMinutes, SanctionsAppel.travailObligatoire(type))
    val declaration = SanctionsAppel.incident(eleveId, role, gravite, faits, instant)
    val valide = when (geste) {
        GesteSanction.EXCLURE -> exclusion != null
        GesteSanction.PUNIR -> punition != null
        GesteSanction.INCIDENT -> declaration != null
        null -> false
    }

    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = {
            Text(
                when {
                    fait != null -> "Enregistré"
                    geste == GesteSanction.EXCLURE -> SanctionsAppel.questionExclusion(nom)
                    geste == GesteSanction.PUNIR -> SanctionsAppel.questionPunition(nom, type?.libelle ?: "…")
                    geste == GesteSanction.INCIDENT -> SanctionsAppel.questionIncident(nom)
                    else -> nom
                },
            )
        },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (fait != null) {
                    Text(fait!!)
                } else if (geste == null) {
                    if (punit) {
                        TextButton(onClick = { geste = GesteSanction.EXCLURE }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sanction-exclure")) { Text("Exclure du cours") }
                        TextButton(onClick = { geste = GesteSanction.PUNIR }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sanction-punir")) { Text("Donner une punition") }
                    }
                    if (incident) {
                        TextButton(onClick = { instant = java.time.Instant.now(); geste = GesteSanction.INCIDENT }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sanction-incident")) { Text("Déclarer un incident") }
                    }
                } else {
                    if (geste == GesteSanction.PUNIR) {
                        Text("Type de punition", style = MaterialTheme.typography.labelMedium)
                        if (types.isEmpty()) Text("Aucun type disponible.", style = MaterialTheme.typography.bodySmall)
                        types.forEach { t ->
                            FilterChip(selected = type?.id == t.id, onClick = { type = t }, label = { Text(t.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
                        }
                    }
                    if (geste == GesteSanction.INCIDENT) {
                        Text("Rôle de l'élève", style = MaterialTheme.typography.labelMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            SanctionsAppel.ROLES.take(2).forEach { r -> FilterChip(selected = role == r, onClick = { role = r }, label = { Text(SanctionsAppel.libelleRole(r)) }, modifier = Modifier.heightIn(min = 48.dp)) }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            SanctionsAppel.ROLES.drop(2).forEach { r -> FilterChip(selected = role == r, onClick = { role = r }, label = { Text(SanctionsAppel.libelleRole(r)) }, modifier = Modifier.heightIn(min = 48.dp)) }
                        }
                        Text("Gravité", style = MaterialTheme.typography.labelMedium)
                        SanctionsAppel.GRAVITES.forEach { g -> FilterChip(selected = gravite == g, onClick = { gravite = g }, label = { Text(SanctionsAppel.libelleGravite(g)) }, modifier = Modifier.heightIn(min = 48.dp)) }
                        OutlinedTextField(faits, { faits = it }, label = { Text("Faits constatés (internes)") }, modifier = Modifier.fillMaxWidth().testTag("incident-faits"))
                        Text(SanctionsAppel.AVERTISSEMENT_INCIDENT, style = MaterialTheme.typography.bodySmall)
                    } else {
                        OutlinedTextField(
                            motif, { motif = it },
                            label = { Text("Motif écrit pour la famille") },
                            supportingText = { Text("${motif.trim().length}/${SanctionsAppel.MAX_MOTIF}") },
                            modifier = Modifier.fillMaxWidth().testTag("sanction-motif"),
                        )
                        Text(SanctionsAppel.AVERTISSEMENT_MOTIF, style = MaterialTheme.typography.bodySmall)
                        OutlinedTextField(
                            travail, { travail = it },
                            label = { Text(if (geste == GesteSanction.EXCLURE || SanctionsAppel.travailObligatoire(type)) "Travail à faire (obligatoire)" else "Travail à faire (facultatif)") },
                            modifier = Modifier.fillMaxWidth().testTag("sanction-travail"),
                        )
                    }
                    if (geste == GesteSanction.EXCLURE) {
                        Text("Comment rejoint-il la vie scolaire ?", style = MaterialTheme.typography.labelMedium)
                        SanctionsAppel.ACCOMPAGNEMENTS.forEach { a ->
                            FilterChip(selected = accompagne == a, onClick = { accompagne = a }, label = { Text(SanctionsAppel.libelleAccompagnement(a)) }, modifier = Modifier.heightIn(min = 48.dp))
                        }
                    }
                    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                }
            }
        },
        confirmButton = {
            if (fait != null) {
                TextButton(onClick = { fermer() }) { Text("Fermer") }
            } else if (geste != null) {
                TextButton(
                    enabled = !envoi && valide,
                    modifier = Modifier.testTag("sanction-confirmer"),
                    onClick = {
                        envoi = true
                        erreur = null
                        portee.launch {
                            val client = modele.client!!
                            try {
                                fait = when (geste) {
                                    GesteSanction.EXCLURE -> exclusion!!.let { b -> SanctionsAppel.infoExclusion(nom, modele.cles.executer(SanctionsAppel.intentionExclusion(appelId, b)) { k -> client.exclureDuCours(appelId, b, k) }).also { modele.exclusionsNonTransmises.remove(eleveId) } }
                                    GesteSanction.PUNIR -> punition!!.let { b -> SanctionsAppel.infoPunition(nom, modele.cles.executer(SanctionsAppel.intentionPunition(b)) { k -> client.donnerPunition(b, k) }.first()) }
                                    GesteSanction.INCIDENT -> declaration!!.let { b -> SanctionsAppel.infoIncident(modele.cles.executer(SanctionsAppel.intentionIncident(b)) { k -> client.declarerIncident(b, k) }) }
                                    null -> null
                                }
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = if (geste == GesteSanction.EXCLURE && ExclusionRepli.nonTransmise(e)) {
                                    modele.exclusionsNonTransmises[eleveId] = nom
                                    ExclusionRepli.CONSIGNE
                                } else if (e is ErreurApi.HorsLigne) {
                                    SanctionsAppel.MESSAGE_COUPURE
                                } else {
                                    e.message ?: "L'enregistrement a échoué."
                                }
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text("Confirmer") }
            }
        },
        dismissButton = {
            if (fait == null) TextButton(enabled = !envoi, onClick = { if (geste != null) { geste = null; erreur = null } else fermer() }) { Text(if (geste != null) "Retour" else "Annuler") }
        },
    )
}
