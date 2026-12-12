# Vela zeneelemző: Essentia (AGPL-3.0) a képben, a modellek (CC BY-NC-SA 4.0) nem – ezeket első
# induláskor tölti le a /models kötetbe. Csak linux/amd64: az essentia-tensorflow kereke csak arra
# készül.
FROM python:3.14-slim-trixie
# ffmpeg: minden hangformátum beolvasásához és a hangosság méréséhez (EBU R128).
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata ffmpeg \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --user-group --home-dir /work --no-create-home vela \
    && mkdir /models /work \
    && chown vela:vela /models /work
COPY requirements.txt /app/requirements.txt
RUN pip install --no-cache-dir --root-user-action=ignore -r /app/requirements.txt
COPY vela_analyzer/ /app/vela_analyzer/
COPY tests/ /app/tests/
WORKDIR /app
# Ugyanazzal a felhasználóval fut, mint a szerver, így olvashatja az adatmappában a tokenjét.
USER vela
ENV PYTHONUNBUFFERED=1 PYTHONDONTWRITEBYTECODE=1 TF_CPP_MIN_LOG_LEVEL=2 VELA_MODELS_DIR=/models VELA_TMP_DIR=/work
VOLUME /models
ENTRYPOINT ["python", "-m", "vela_analyzer"]
