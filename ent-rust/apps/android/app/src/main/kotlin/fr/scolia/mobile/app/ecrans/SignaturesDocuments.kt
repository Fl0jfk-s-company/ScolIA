package fr.scolia.mobile.app.ecrans

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CoffreDocuments
import fr.scolia.mobile.core.DefiCodeDocument
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneASigner
import fr.scolia.mobile.core.MODULE_PARAPHEUR
import fr.scolia.mobile.core.SignaturesDocuments
import fr.scolia.mobile.core.defiSignature
import fr.scolia.mobile.core.demanderCodeSignature
import fr.scolia.mobile.core.documentsASigner
import fr.scolia.mobile.core.lireDocumentASigner
import fr.scolia.mobile.core.parapheur
import fr.scolia.mobile.core.refuserSignature
import fr.scolia.mobile.core.signerParCode
import fr.scolia.mobile.core.signerParPasskey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Les documents à signer (les miens, ou le parapheur de la direction) avec lecture, signature et refus. */
@Composable
fun SectionASigner(modele: AppModele, parapheur: Boolean) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var annonce by remember { mutableStateOf<String?>(null) }
    annonce?.let { Text(it, Modifier.testTag("signature-annonce"), color = MaterialTheme.colorScheme.primary) }
    Chargeur("signatures-$parapheur-$version", modele::sessionPerdue, {
        Lecture(if (parapheur) client.parapheur() else client.documentsASigner(), false, System.currentTimeMillis())
    }) { lignes, _ ->
        if (lignes.isNotEmpty()) Text("À signer", style = MaterialTheme.typography.titleLarge)
        if (parapheur && lignes.isEmpty()) Text("Rien n'attend votre signature.", Modifier.testTag("parapheur-vide"))
        lignes.forEach { l ->
            CarteASigner(modele, l, fait = { annonce = it; version++ })
        }
    }
}

@Composable
private fun CarteASigner(modele: AppModele, l: LigneASigner, fait: (String) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val contexte = LocalContext.current
    var pages by remember { mutableStateOf<List<Bitmap>>(emptyList()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var enCours by remember { mutableStateOf(false) }
    var defi by remember { mutableStateOf<DefiCodeDocument?>(null) }
    var code by remember { mutableStateOf("") }
    var refus by remember { mutableStateOf(false) }
    var motif by remember { mutableStateOf("") }

    fun lancer(bloc: suspend () -> Unit) {
        if (enCours) return
        enCours = true
        erreur = null
        portee.launch {
            try {
                bloc()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'action n'a pas abouti."
            }
            enCours = false
        }
    }

    Card(Modifier.fillMaxWidth().testTag("a-signer-${l.signataireId}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(l.titre, style = MaterialTheme.typography.titleMedium)
            SignaturesDocuments.echeance(l)?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            l.formuleDelegation?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            erreur?.let { MessageErreur(it) }
            TextButton(onClick = {
                if (pages.isNotEmpty()) pages = emptyList()
                else lancer {
                    val octets = client.lireDocumentASigner(l.signataireId)
                    if (!CoffreDocuments.estPdf(octets)) erreur = CoffreDocuments.MESSAGE_ILLISIBLE
                    else pages = withContext(Dispatchers.IO) { rendre(contexte, octets, contexte.resources.displayMetrics.widthPixels) }
                }
            }, modifier = Modifier.heightIn(min = 48.dp)) { Text(if (pages.isEmpty()) "Lire le document" else "Masquer le document") }
            pages.forEachIndexed { i, p ->
                Image(
                    p.asImageBitmap(), contentDescription = null, contentScale = ContentScale.FillWidth,
                    modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Page ${i + 1} sur ${pages.size}" },
                )
            }
            if (SignaturesDocuments.aLEtablissement(l)) Text(SignaturesDocuments.MENTION_PAPIER)
            if (SignaturesDocuments.parPasskey(l)) {
                Button(enabled = !enCours, onClick = {
                    lancer {
                        val d = client.defiSignature(l.signataireId)
                        val assertion = modele.signerDefi(d.options)
                        fait(SignaturesDocuments.message(client.signerParPasskey(d.defiId, assertion)))
                    }
                }, modifier = Modifier.heightIn(min = 48.dp).testTag("signer-passkey")) { Text("Signer avec ma clé d'accès") }
            }
            if (SignaturesDocuments.parCode(l)) {
                TextButton(enabled = !enCours, onClick = { lancer { defi = client.demanderCodeSignature(l.signataireId) } },
                    modifier = Modifier.heightIn(min = 48.dp)) { Text("Recevoir un code") }
                defi?.let { d ->
                    Text("Code envoyé à ${d.canalMasque}.")
                    OutlinedTextField(code, { code = it }, label = { Text("Code reçu") }, modifier = Modifier.fillMaxWidth())
                    Button(enabled = !enCours && code.isNotBlank(), onClick = {
                        lancer { fait(SignaturesDocuments.message(client.signerParCode(l.signataireId, d.defiId, code))) }
                    }) { Text("Valider le code") }
                }
            }
            TextButton(onClick = { refus = !refus }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Refuser") }
            if (refus) {
                OutlinedTextField(motif, { motif = it }, label = { Text("Pourquoi refusez-vous ?") }, modifier = Modifier.fillMaxWidth())
                Button(enabled = !enCours, onClick = {
                    if (!SignaturesDocuments.motifValide(motif)) erreur = SignaturesDocuments.MOTIF_TROP_COURT
                    else lancer {
                        client.refuserSignature(l.signataireId, motif)
                        fait("Refus enregistré.")
                    }
                }) { Text("Confirmer le refus") }
            }
        }
    }
}

/** Parapheur de la direction. */
@Composable
fun EcranParapheur(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Parapheur")
        SectionASigner(modele, parapheur = true)
    }
}

/** Écran du module (registre). */
val ecranParapheur = EcranDeclare(MODULE_PARAPHEUR) { m, _, _ -> EcranParapheur(m) }
