package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Pièces demandées à la famille (socle 7, lot D5) : décodage, états, corps du dépôt. */
class PiecesDossierTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val json = """[{"prenom":"Léa","lignes":[
      {"demande_id":"d1","type_code":"identite","libelle":"Pièce d'identité","obligatoire":true,"echeance":"2027-01-15","motif":"Sortie","etat":"refusee","refus_motif":"Illisible","conseil":""}]}]"""

    @Test
    fun decode_et_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /documents/pieces/mes-demandes" to ReponseHttp(200, json)))
        val l = client(s).mesPiecesDossier()
        val p = l.single().lignes.single()
        assertEquals("Léa", l.single().prenom)
        assertEquals("Refusée : Illisible", PiecesDossier.etat(p))
        assertEquals("Pour le 15/01/2027", PiecesDossier.echeance(p))
        assertTrue(PiecesDossier.aDeposer(p))
        assertFalse(PiecesDossier.aDeposer(p.copy(etat = "a_controler")))
    }

    @Test
    fun rien_a_envoyer_sans_photo() {
        assertNull(PiecesDossier.corps(emptyList()))
        assertNull(PiecesDossier.corps(listOf(ByteArray(0))))
        assertNull(PiecesDossier.corps(List(PiecesDossier.PHOTOS_MAX + 1) { byteArrayOf(1) }))
        assertEquals(listOf("AQI="), PiecesDossier.corps(listOf(byteArrayOf(1, 2)))?.fichiers)
    }
}
