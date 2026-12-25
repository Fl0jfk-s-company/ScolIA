package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Reçus et quittances de la famille (socle 25, P1d) : décodage du JSON serveur, module famille seulement, libellés. */
class RecusTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val jsonTest = Json { ignoreUnknownKeys = true }
    private val reponse = """[
      {"id":"r2","numero":"Q000012","nature":"quittance","foyer_id":"f1","reglement_id":"g1","facture_id":"fa1","montant_centimes":8000,
       "moyen":"cheque","date_effet":"2026-09-01","payeur_libelle":"Grand-mère Durand","reference":"CHQ 4512","recu_annule_id":null,
       "empreinte":"abc","emis_le":"2026-09-01T10:00:01Z","champ_futur":1,
       "lignes":[{"rang":1,"facture_id":"fa1","facture_numero":"F2026-0042","montant_centimes":8000,"reste_apres_centimes":0}],"conforme":true},
      {"id":"r1","numero":"R000031","nature":"recu","foyer_id":"f1","reglement_id":"g1","montant_centimes":12000,"moyen":"cheque",
       "date_effet":"2026-09-01","empreinte":"abd","emis_le":"2026-09-01T10:00:00Z","lignes":[],"conforme":false}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_MES_RECUS))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_MES_RECUS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("paiements.lire", "etablissement"))).contient(MODULE_MES_RECUS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_les_recus_et_ignore_les_champs_futurs() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/mes-recus" to ReponseHttp(200, reponse)))
        val l = client(s).mesRecus()
        assertEquals(2, l.size)
        val q = l.first { it.nature == "quittance" }
        assertEquals("fa1", q.factureId)
        assertEquals(8_000, q.lignes.single().montantCentimes)
        assertNull(l.first { it.nature == "recu" }.factureId)
    }

    @Test
    fun libelles_montants_et_dates() {
        assertEquals("1 234,56 €", Recus.euros(123_456))
        assertEquals("0,05 €", Recus.euros(5))
        assertEquals("-12,00 €", Recus.euros(-1_200))
        assertEquals("01/09/2026", Recus.date("2026-09-01"))
        assertEquals("n'importe", Recus.date("n'importe"))
        val q = jsonTest.decodeFromString(ListSerializer(RecuFamille.serializer()), reponse).first()
        assertEquals("Quittance Q000012 · 80,00 €", Recus.titre(q))
        assertEquals("Chèque · 01/09/2026 · payé par Grand-mère Durand", Recus.sousTitre(q))
        assertEquals("F2026-0042 : 80,00 € · reste dû 0,00 €", Recus.libelleLigne(q.lignes.single()))
        assertEquals("Pièce d'annulation", Recus.libelleNature("annulation"))
    }

    @Test
    fun ordre_recent_d_abord_et_alerte_si_empreinte_alteree() {
        val l = jsonTest.decodeFromString(ListSerializer(RecuFamille.serializer()), reponse)
        assertEquals(listOf("Q000012", "R000031"), Recus.ordonnes(l).map { it.numero })
        assertNull(Recus.alerteConformite(l[0]))
        assertTrue(Recus.alerteConformite(l[1])!!.contains("empreinte"))
    }
}
